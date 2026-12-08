// Link destinations, and the syntax of the blocks the selection does not
// touch, kept out of layout by the web editor's rules.
// @ref LLP 1045 D1, D5 — which runs are hidden is
// `exact_markdown_editor::link_destinations` (the styler's `l`) and the
// styler's `h`. Where a caret sits beside one, what a deletion or
// replacement across one changes, and what a copy takes follow that crate's
// `Editor::select`, `remove`, `replace_visible` and `copy_range`. This file
// reimplements them over the styler's marks, since the crate's projection
// hides all syntax and the field shows the syntax of the blocks the
// selection touches. The styler marks each destination `.markupHidden` with
// its link's index and its `[` `.markupOpener`, and other hidden syntax
// `.markupHidden` with `hiddenSyntax`; TextKit 2 asks this editor
// for each paragraph it lays out and draws a copy whose hidden code units
// are zero-width spaces (U+200B) where the shown text may break a line and
// word joiners (U+2060) elsewhere, so the paragraph breaks where its shown
// text does (`MarkupRuns.editor` measures the same fillers). The
// storage keeps the source, so offsets, native undo and copy stay source
// offsets, and `layoutManager` is never touched (it would switch the view
// to TextKit 1).
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif
import CoreText
import ExactKit

/// Classification of each UTF-16 code unit in a Markdown editor paragraph
/// for zero-width filler selection, shared by TextKit 2 drawing
/// (`MarkupEditor.textContentStorage`) and measurement (`MarkupRuns.editor`).
enum MarkupUnitKind {
    static let visible: UInt8 = 0
    static let hiddenSyntax: UInt8 = 1
    static let atomHead: UInt8 = 2
    static let atomRest: UInt8 = 3
    static let taskHead: UInt8 = 4
    static let taskRest: UInt8 = 5

    static func isHidden(_ kind: UInt8) -> Bool {
        kind == hiddenSyntax || kind == atomRest || kind == taskRest
    }
}

/// Line-break opportunities over the displayed UTF-16 text (inline atoms and
/// task checkboxes represented as U+FFFC), shared by TextKit 2 drawing and
/// `MarkupRuns.editor` so hidden spans always receive the same U+200B / U+2060
/// filler. They are TextKit 2's (`TextEngine.textKitLineBreaks`), so a
/// hidden span leaves the shown text's lines as TextKit 2 breaks them.
struct MarkupShownBreaks {
    private let shownUnits: [UInt16]
    private let shownBefore: [Int]
    private let breaks: Set<Int>
    /// For each shown offset, the first at or after it that is a break
    /// opportunity or no hanging space: the end of a run of spaces, found
    /// once for the whole run.
    private let spacesEnd: [Int]

    /// The spaces TextKit 2 hangs at a line's end: CSS's, and the no-break
    /// space (`LineBreakPlan.prepare`'s `textKit`).
    private static func hangs(_ unit: UInt16) -> Bool { TextEngine.hangingSpace(unit) || unit == 0xA0 }

    init(units: [UInt16], kind: [UInt8]) {
        assert(units.count == kind.count)
        let n = units.count
        var shownUnits: [UInt16] = []
        shownUnits.reserveCapacity(n)
        var shownBefore = [Int](repeating: 0, count: n)
        for i in 0..<n {
            shownBefore[i] = shownUnits.count
            if kind[i] == MarkupUnitKind.visible { shownUnits.append(units[i]) }
            else if kind[i] == MarkupUnitKind.atomHead || kind[i] == MarkupUnitKind.taskHead { shownUnits.append(0xFFFC) }
        }
        let breaks: Set<Int>
        if shownUnits.count > 1 {
            let shownText = String(decoding: shownUnits, as: UTF16.self) as NSString
            breaks = Set(TextEngine.textKitLineBreaks(shownText, length: shownUnits.count))
        } else {
            breaks = []
        }
        var spacesEnd = [Int](repeating: shownUnits.count, count: shownUnits.count + 1)
        for k in stride(from: shownUnits.count - 1, through: 0, by: -1) {
            spacesEnd[k] = (breaks.contains(k) || !Self.hangs(shownUnits[k])) ? k : spacesEnd[k + 1]
        }
        self.breaks = breaks
        self.spacesEnd = spacesEnd
        self.shownUnits = shownUnits
        self.shownBefore = shownBefore
    }

    /// Whether a hidden span beginning at source UTF-16 offset `index` should
    /// allow a line break (U+200B) rather than forbid one (U+2060). A task
    /// checkbox stays attached to its first word, and a hidden span at the
    /// start of a paragraph never invites a break.
    ///
    /// After a space, the span is U+200B wherever the shown text breaks after
    /// that run of spaces or the run ends the line (the paragraph's end or a
    /// forced break). Before U+2060, which is no space, TextKit 2 hangs none
    /// of the spaces and wraps the line early; before U+200B it lays the line
    /// out as the shown text, the break staying after the spaces (UAX #14 LB7
    /// and LB8).
    func allowsBreak(at index: Int, afterTask: Bool) -> Bool {
        guard !afterTask, index >= 0, index < shownBefore.count else { return false }
        let k = shownBefore[index]
        guard k > 0, k <= shownUnits.count, !TextEngine.forcedBreak(shownUnits[k - 1]) else { return false }
        guard Self.hangs(shownUnits[k - 1]) else { return k < shownUnits.count && breaks.contains(k) }
        let end = spacesEnd[k]
        assert(end >= k && end <= shownUnits.count)
        return end == shownUnits.count || TextEngine.forcedBreak(shownUnits[end]) || breaks.contains(end)
    }

    func fillerCharacter(at index: Int, afterTask: Bool) -> Character {
        allowsBreak(at: index, afterTask: afterTask) ? "\u{200B}" : "\u{2060}"
    }
}

extension MarkupEditor: NSTextContentStorageDelegate {
    func textContentStorage(_ textContentStorage: NSTextContentStorage, textParagraphWith range: NSRange) -> NSTextParagraph? {
        guard let storage = textContentStorage.textStorage, storage.hidesSource(in: range) else { return nil }
        let shown = NSMutableAttributedString(attributedString: storage.attributedSubstring(from: range))
        let n = shown.length
        guard n > 0 else { return NSTextParagraph(attributedString: shown) }
        let all = NSRange(location: 0, length: n)
        var kind = [UInt8](repeating: MarkupUnitKind.visible, count: n)
        var attachments: [(Int, NSTextAttachment)] = []
        shown.enumerateAttribute(.markupHidden, in: all) { value, run, _ in
            if value != nil { for i in run.location..<NSMaxRange(run) { kind[i] = MarkupUnitKind.hiddenSyntax } }
        }
        shown.enumerateAttribute(.markupAtom, in: all) { value, run, _ in
            guard let atom = value as? MarkupAtom else { return }
            let startsHere = storage.atomRange(at: range.location + run.location)?.location == range.location + run.location
            for i in run.location..<NSMaxRange(run) { kind[i] = MarkupUnitKind.atomRest }
            if startsHere {
                kind[run.location] = MarkupUnitKind.atomHead
                attachments.append((run.location, AtomAttachment(atom)))
            }
        }
        shown.enumerateAttribute(.markupTask, in: all) { value, run, _ in
            guard let task = value as? MarkupTask else { return }
            let startsHere = storage.taskRange(at: range.location + run.location)?.location == range.location + run.location
            for i in run.location..<NSMaxRange(run) { kind[i] = MarkupUnitKind.taskRest }
            if startsHere {
                kind[run.location] = MarkupUnitKind.taskHead
                attachments.append((run.location, TaskBoxAttachment(task)))
            }
        }
        let units = Array(shown.string.utf16)
        let shownBreaks = MarkupShownBreaks(units: units, kind: kind)
        shown.removeAttribute(.markupAtom, range: all)
        shown.removeAttribute(.markupTask, range: all)
        var i = 0
        while i < n {
            guard MarkupUnitKind.isHidden(kind[i]) else { i += 1; continue }
            var j = i + 1
            while j < n, MarkupUnitKind.isHidden(kind[j]) { j += 1 }
            // A task's box stays on its first word's line.
            let afterTask = (i..<j).contains { kind[$0] == MarkupUnitKind.taskRest }
            let filler = shownBreaks.fillerCharacter(at: i, afterTask: afterTask)
            let hiddenRange = NSRange(location: i, length: j - i)
            if i > 0, kind[i - 1] == MarkupUnitKind.visible, units[i - 1] == 0x0B {
                // Under a non-rectangular container, TextKit 2 strands a hidden
                // filler on an empty line if it starts a separate attribute run
                // after a vertical tab (U+000B). Reuse the vertical tab's
                // attributes without `.kern` (U+000B has zero advance) so both
                // stay in one run.
                var attrs = shown.attributes(at: i - 1, effectiveRange: nil)
                attrs.removeValue(forKey: .kern)
                shown.removeAttribute(.kern, range: NSRange(location: i - 1, length: 1))
                shown.setAttributes(attrs, range: hiddenRange)
            } else {
                // Hidden zero-width fillers must never inherit authored letter-spacing.
                shown.removeAttribute(.kern, range: hiddenRange)
            }
            var subRanges: [NSRange] = []
            shown.enumerateAttributes(in: hiddenRange) { _, sub, _ in subRanges.append(sub) }
            for sub in subRanges {
                shown.replaceCharacters(in: sub, with: String(repeating: filler, count: sub.length))
            }
            i = j
        }
        for (offset, attachment) in attachments {
            let slot = NSRange(location: offset, length: 1)
            shown.replaceCharacters(in: slot, with: "\u{FFFC}")
            shown.addAttribute(.attachment, value: attachment, range: slot)
        }
        assert(shown.length == n)
        return NSTextParagraph(attributedString: shown)
    }
}

extension MarkupEditor {
    /// The `.markupHidden` value of syntax outside the blocks the selection
    /// touches; it names no link.
    static let hiddenSyntax: NSString = "syntax"

    /// The hidden run with `start <= p <= end`; a link's destination only,
    /// unless `syntax`.
    static func hidden(at p: Int, in s: NSAttributedString, syntax: Bool = true) -> NSRange? {
        let all = NSRange(location: 0, length: s.length)
        for q in [p, p - 1] where q >= 0 && q < s.length {
            var run = NSRange()
            if let value = s.attribute(.markupHidden, at: q, longestEffectiveRange: &run, in: all),
               syntax || value is Int { return run }
        }
        return nil
    }

    /// The grapheme boundary before `p`, or after it.
    static func step(_ p: Int, backward: Bool, in s: NSAttributedString) -> Int {
        let text = s.string as NSString
        if backward { return p > 0 ? text.rangeOfComposedCharacterSequence(at: p - 1).location : 0 }
        return p < text.length ? NSMaxRange(text.rangeOfComposedCharacterSequence(at: p)) : text.length
    }

    /// Where a person's selection lands. A caret in a run, or at its start,
    /// sits after it (the crate's `canonical`); a range's ends inside one
    /// go to its outer edges. Both edges are drawn at one place, so an end
    /// that steps from one edge onto the run steps on over the next visible
    /// grapheme, as the web editor's caret does around `display: none`.
    /// Hidden syntax counts only for a press, which lands against the layout
    /// it began on: a press against hidden source always lands after the
    /// contiguous hidden runs regardless of the prior caret (including when
    /// the hit leaves the native selection unchanged), while a caret a key
    /// or a script puts beside hidden syntax keeps its place and the restyle
    /// that follows shows the syntax around it.
    func place(_ new: NSRange, from old: NSRange?, in s: NSAttributedString, press: Bool) -> NSRange {
        if !press, let old, old == new { return new }
        // An atom or task checkbox first: a caret inside one goes to its end;
        // stepping backward from a task's content crosses to the previous line.
        let new = Self.outward(new, in: s)
        if press, new.length == 0 {
            var at = new.location
            if let atom = s.atomRange(at: at), at > atom.location {
                at = NSMaxRange(atom)
            }
            var steps = 0
            while steps <= s.length {
                steps += 1
                if let task = s.taskRange(at: at), at < NSMaxRange(task) {
                    at = NSMaxRange(task)
                } else if let run = Self.hidden(at: at, in: s, syntax: true), at < NSMaxRange(run) {
                    at = NSMaxRange(run)
                } else {
                    break
                }
            }
            assert(at <= s.length)
            return NSRange(location: at, length: 0)
        }
        if new.length == 0, let task = s.taskRange(at: new.location) {
            let a = task.location, b = NSMaxRange(task)
            let o = old.flatMap { $0.length == 0 ? $0.location : nil }
            if o == b, new.location < b, a > 0 {
                return NSRange(location: Self.step(a, backward: true, in: s), length: 0)
            }
            return NSRange(location: b, length: 0)
        }
        if new.length == 0, let atom = s.atomRange(at: new.location), new.location > atom.location {
            return NSRange(location: NSMaxRange(atom), length: 0)
        }
        if new.length == 0 {
            let p = new.location, o = old.flatMap { $0.length == 0 ? $0.location : nil }
            guard let run = Self.hidden(at: p, in: s, syntax: false) else { return new }
            let a = run.location, b = NSMaxRange(run)
            let back = a > 0 ? Self.step(a, backward: true, in: s) : b
            let at: Int
            if p == b { at = o == a ? Self.step(b, backward: false, in: s) : b }
            else if p == a { at = o == b ? back : b }
            // Inside: one step from an edge (UIKit's arrow) crosses on.
            else if o == b, p == Self.step(b, backward: true, in: s) { at = back }
            else if o == a, p == Self.step(a, backward: false, in: s) { at = Self.step(b, backward: false, in: s) }
            else { at = b }
            return NSRange(location: at, length: 0)
        }
        var start = new.location, end = NSMaxRange(new)
        if let run = Self.hidden(at: start, in: s, syntax: press), start < NSMaxRange(run) {
            if !press, old?.location == NSMaxRange(run), run.location > 0 {
                start = Self.step(run.location, backward: true, in: s)
            } else { start = run.location }
        }
        if let run = Self.hidden(at: end, in: s, syntax: press), end > run.location {
            if !press, old.map(NSMaxRange) == run.location {
                end = Self.step(NSMaxRange(run), backward: false, in: s)
            } else { end = NSMaxRange(run) }
        }
        return NSRange(location: start, length: max(start, end) - start)
    }

    func crossing(_ caret: Int, backward: Bool, in s: NSAttributedString) -> Int? {
        guard let run = Self.hidden(at: caret, in: s, syntax: false) else { return nil }
        let a = run.location, b = NSMaxRange(run)
        if backward, caret > a { return a }
        if !backward, caret < b { return b }
        return nil
    }

    /// `range` with each end inside an atom or task checkbox moved to its
    /// outer edge, so an edit or a copy takes it whole or not at all.
    static func outward(_ range: NSRange, in s: NSAttributedString) -> NSRange {
        guard range.length > 0 else { return range }
        var start = range.location, end = NSMaxRange(range)
        if let atom = s.atomRange(at: start), start > atom.location { start = atom.location }
        if let atom = s.atomRange(at: end), end > atom.location { end = NSMaxRange(atom) }
        if let task = s.taskRange(at: start), start > task.location { start = task.location }
        if let task = s.taskRange(at: end), end > task.location { end = NSMaxRange(task) }
        return NSRange(location: start, length: end - start)
    }

    func rewrite(_ range: NSRange, with text: String, selection: NSRange, intent: MarkupEditIntent = .replace, in s: NSAttributedString) -> MarkupRewrite? {
        // A native edit that would take part of an atom or task prefix takes
        // all of it; text typed inside one lands after it.
        if range.length == 0, let task = s.taskRange(at: range.location) {
            let at = NSMaxRange(task)
            return MarkupRewrite(edits: [(NSRange(location: at, length: 0), text)], caret: at + text.utf16.count)
        }
        if range.length == 0, let atom = s.atomRange(at: range.location), range.location > atom.location {
            let at = NSMaxRange(atom)
            return MarkupRewrite(edits: [(NSRange(location: at, length: 0), text)], caret: at + text.utf16.count)
        }
        let wide = Self.outward(range, in: s)
        if let hidden = rewriteHidden(wide, with: text, selection: selection, intent: intent, in: s) { return hidden }
        guard wide != range else { return nil }
        return MarkupRewrite(edits: [(wide, text)], caret: wide.location + text.utf16.count)
    }

    /// The outermost hidden link destination whose link encloses `first` and
    /// that `selection` crosses, or nil when none is crossed.
    private static func crossedDestination(enclosing first: NSRange, in selection: NSRange, of s: NSAttributedString) -> NSRange? {
        let start = NSMaxRange(first)
        let limit = min(NSMaxRange(selection), s.length)
        guard start < limit else { return nil }
        let all = NSRange(location: 0, length: s.length)
        var openedAfter: Set<Int> = []
        var crossed: NSRange?
        s.enumerateAttributes(in: NSRange(location: start, length: limit - start)) { attributes, run, _ in
            if let openerIndex = attributes[.markupOpener] as? Int {
                openedAfter.insert(openerIndex)
            }
            if let linkIndex = attributes[.markupHidden] as? Int, !openedAfter.contains(linkIndex) {
                var full = NSRange()
                _ = s.attribute(.markupHidden, at: run.location, longestEffectiveRange: &full, in: all)
                if let open = opener(of: full, in: s), NSMaxRange(open) <= first.location {
                    crossed = full
                }
            }
        }
        return crossed
    }

    /// Return over `selection` keeps what typing over it keeps (`rewrite`):
    /// the selection's later parts are deleted, and the newline command runs
    /// over its first part, the one typed text would replace, so it ends
    /// where kept source begins. When the selection crosses a link's closing
    /// destination enclosing that first part, every part is deleted and the
    /// break lands after the retained destination. Nil when typing would
    /// replace the selection as it is.
    func newline(over selection: NSRange, in s: NSAttributedString) -> (source: String, selection: NSRange)? {
        guard selection.length > 0,
              let typed = rewrite(selection, with: "\n", selection: selection, in: s), let first = typed.edits.first else { return nil }
        assert(zip(typed.edits, typed.edits.dropFirst()).allSatisfy { NSMaxRange($0.range) <= $1.range.location })
        let source = NSMutableString(string: s.string)
        let wide = Self.outward(selection, in: s)
        if let destination = Self.crossedDestination(enclosing: first.range, in: wide, of: s) {
            assert(typed.edits.allSatisfy { NSMaxRange($0.range) <= destination.location || $0.range.location >= NSMaxRange(destination) })
            let removedBefore = typed.edits.reduce(0) { $0 + (NSMaxRange($1.range) <= destination.location ? $1.range.length : 0) }
            for edit in typed.edits.reversed() { source.deleteCharacters(in: edit.range) }
            let at = NSMaxRange(destination) - removedBefore
            assert(at >= 0 && at <= source.length)
            return (source as String, NSRange(location: at, length: 0))
        }
        // In order, so deleting the later parts leaves the first where it is.
        for edit in typed.edits.dropFirst().reversed() { source.deleteCharacters(in: edit.range) }
        return (source as String, first.range)
    }

    private func rewriteHidden(_ range: NSRange, with text: String, selection: NSRange, intent: MarkupEditIntent, in s: NSAttributedString) -> MarkupRewrite? {
        // Select All owns the whole source, its destinations too.
        if range.location == 0, range.length == s.length, selection.location == 0, selection.length == s.length { return nil }
        let caret = selection.length == 0 ? selection.location : nil
        if range.length == 0 {
            // Pointer placement already moves taps past ordinary hidden syntax;
            // a collapsed insertion at a scripted or keyboard caret redirects
            // only out of a hidden link destination.
            guard let run = Self.hidden(at: range.location, in: s, syntax: false),
                  range.location > run.location, range.location < NSMaxRange(run) else { return nil }
            let at = NSMaxRange(run)
            return MarkupRewrite(edits: [(NSRange(location: at, length: 0), text)], caret: at + text.utf16.count)
        }
        // Hidden source stays, and so does a link's `[`: without it the
        // destination would read as text (the web hides both). Hidden
        // syntax is met only past the selection's blocks, by a native range
        // such as a word's deletion.
        var parts: [NSRange] = []
        var at = range.location, keeps = false
        s.enumerateAttributes(in: range) { attributes, run, _ in
            guard attributes[.markupHidden] != nil || attributes[.markupOpener] != nil else { return }
            keeps = true
            if run.location > at { parts.append(NSRange(location: at, length: run.location - at)) }
            at = NSMaxRange(run)
        }
        guard keeps else { return nil }
        if NSMaxRange(range) > at { parts.append(NSRange(location: at, length: NSMaxRange(range) - at)) }
        guard let first = parts.first else {
            // Only kept source: a directional deletion from a caret beside a
            // link's `[` takes the grapheme past it, as the crate's `remove`
            // does; any other empty replacement removes nothing. Text lands
            // where a caret there sits, after the run.
            guard !text.isEmpty else { return Self.past(range, from: caret, intent: intent, in: s) ?? MarkupRewrite(edits: [], caret: nil) }
            let place = Self.hidden(at: range.location, in: s).map { NSMaxRange($0) } ?? range.location
            return MarkupRewrite(edits: [(NSRange(location: place, length: 0), text)], caret: place + text.utf16.count)
        }
        let edits = parts.enumerated().map { (i, part) in (range: part, text: i == 0 ? text : "") }
        return MarkupRewrite(edits: edits, caret: first.location + text.utf16.count)
    }

    /// A directional deletion of a link's `[` from the caret beside it, as one
    /// of the grapheme on its far side, past the source a ranged edit keeps
    /// there too: hidden runs and other links' `[`. An atom or a task
    /// checkbox there goes whole (`outward`).
    static func past(_ range: NSRange, from caret: Int?, intent: MarkupEditIntent, in s: NSAttributedString) -> MarkupRewrite? {
        guard intent == .deleteBackward || intent == .deleteForward else { return nil }
        var opener = NSRange()
        guard let caret, range.length > 0, range.location < s.length,
              s.attribute(.markupOpener, at: range.location, longestEffectiveRange: &opener, in: NSRange(location: 0, length: s.length)) != nil,
              NSLocationInRange(NSMaxRange(range) - 1, opener) else { return nil }
        if intent == .deleteBackward, caret == NSMaxRange(range) {
            let p = pastKept(opener.location, backward: true, in: s)
            guard p > 0 else { return MarkupRewrite(edits: [], caret: nil) }
            let bound = step(p, backward: true, in: s)
            // Exclude protected source when a source grapheme (such as `)\u0301`)
            // straddles a preceding hidden destination or link opener.
            var from = p - 1
            while from > bound, !isKept(at: from - 1, in: s) { from -= 1 }
            let gone = outward(NSRange(location: from, length: p - from), in: s)
            assert(gone.length > 0 && NSMaxRange(gone) <= opener.location)
            assert((gone.location..<NSMaxRange(gone)).allSatisfy { !isKept(at: $0, in: s) })
            return MarkupRewrite(edits: [(gone, "")], caret: gone.location)
        }
        guard intent == .deleteForward, caret == range.location else { return nil }
        let q = pastKept(NSMaxRange(opener), backward: false, in: s)
        guard q < s.length else { return MarkupRewrite(edits: [], caret: nil) }
        let bound = step(q, backward: false, in: s)
        var to = q + 1
        while to < bound, !isKept(at: to, in: s) { to += 1 }
        let gone = outward(NSRange(location: q, length: to - q), in: s)
        assert(gone.length > 0 && gone.location >= NSMaxRange(opener))
        assert((gone.location..<NSMaxRange(gone)).allSatisfy { !isKept(at: $0, in: s) })
        return MarkupRewrite(edits: [(gone, "")], caret: caret)
    }

    private static func isKept(at index: Int, in s: NSAttributedString) -> Bool {
        s.attribute(.markupHidden, at: index, effectiveRange: nil) != nil
            || s.attribute(.markupOpener, at: index, effectiveRange: nil) != nil
    }

    /// The far edge of the kept source (`rewriteHidden`'s: hidden runs and
    /// links' `[`) that adjoins `p` in the direction given; `p` when none does.
    private static func pastKept(_ p: Int, backward: Bool, in s: NSAttributedString) -> Int {
        precondition(p >= 0 && p <= s.length)
        let all = NSRange(location: 0, length: s.length)
        var p = p
        // Each pass moves `p` by at least one code unit.
        for _ in 0...s.length {
            let q = backward ? p - 1 : p
            guard q >= 0, q < s.length else { return p }
            var run = NSRange()
            guard s.attribute(.markupHidden, at: q, longestEffectiveRange: &run, in: all) != nil
                    || s.attribute(.markupOpener, at: q, longestEffectiveRange: &run, in: all) != nil else { return p }
            assert(NSLocationInRange(q, run))
            p = backward ? run.location : NSMaxRange(run)
        }
        preconditionFailure("kept source runs past the text's end")
    }

    func copyRange(_ range: NSRange, in s: NSAttributedString) -> NSRange {
        guard range.length > 0 else { return range }
        let range = Self.outward(range, in: s)
        var a = range.location, b = NSMaxRange(range)
        // Expand only over hidden link destinations and their `[` openers,
        // never into an untouched neighbouring block's hidden syntax.
        if let run = Self.hidden(at: a, in: s, syntax: false), NSMaxRange(run) == a { a = run.location }
        if let run = Self.hidden(at: b, in: s, syntax: false), run.location == b {
            b = NSMaxRange(run)
            // A label copied with its destination takes its `[` too.
            if let opener = Self.opener(of: run, in: s), NSMaxRange(opener) == a { a = opener.location }
        }
        return NSRange(location: a, length: b - a)
    }

    /// TextAreaContainer's least width for the line that starts at `index`:
    /// its indent and the first cluster or box it shows, after the fillers it
    /// starts with (hidden units, and the source's own zero-width spaces and
    /// word joiners, which the measure cannot tell apart from them), rounded
    /// up to a whole point. Given less, TextKit 2 puts a cluster wider than
    /// the line on a line of its own, apart from the fillers before it and
    /// after it, so they take lines the shown text does not have. It fits a
    /// cluster as wide as it is in its line, which can be wider than alone by
    /// less than a point (`# שלום`). The measure widens the same lines
    /// (`LineBreakPlan.next`).
    func leastLineWidth(at index: Int, in s: NSAttributedString, line: CGFloat) -> CGFloat {
        let text = s.string as NSString, n = text.length
        assert(index >= 0 && index < n)
        // Whether `p` starts the atom or task box `key` marks there; nil
        // outside one. A marked range ends where its mark does.
        func head(_ key: NSAttributedString.Key, at p: Int) -> Bool? {
            guard s.attribute(key, at: p, effectiveRange: nil) != nil else { return nil }
            var run = NSRange()
            _ = s.attribute(key, at: p, longestEffectiveRange: &run, in: NSRange(location: 0, length: n))
            return run.location == p
        }
        func filler(_ p: Int) -> Bool {
            if let head = head(.markupTask, at: p) ?? head(.markupAtom, at: p) { return !head }
            let unit = text.character(at: p)
            return s.attribute(.markupHidden, at: p, effectiveRange: nil) != nil || unit == 0x200B || unit == 0x2060
        }
        var j = index
        while j < n, filler(j) { j += 1 }
        guard j < n, !TextEngine.forcedBreak(text.character(at: j)) else { return 0 }
        let attributes = s.attributes(at: j, effectiveRange: nil), face = AtomAttachment.font(attributes)
        let shown: CGFloat
        if s.attribute(.markupTask, at: j, effectiveRange: nil) != nil {
            shown = TaskBoxAttachment.bounds(for: face).width
        } else if let atom = s.attribute(.markupAtom, at: j, effectiveRange: nil) as? MarkupAtom {
            shown = AtomAttachment.bounds(AtomAttachment(atom).width(face), face: face, line: line).width
        } else {
            let cluster = text.rangeOfComposedCharacterSequence(at: j)
            let visible = NSRange(location: j, length: NSMaxRange(cluster) - j)
            assert(visible.length > 0 && NSMaxRange(visible) <= n)
            shown = CGFloat(CTLineGetTypographicBounds(CTLineCreateWithAttributedString(s.attributedSubstring(from: visible)), nil, nil, nil))
        }
        let style = s.attribute(.paragraphStyle, at: index, effectiveRange: nil) as? NSParagraphStyle
        let first = index == 0 || TextEngine.paragraphBreak(text.character(at: index - 1))
        return ((first ? style?.firstLineHeadIndent : style?.headIndent) ?? 0) + shown.rounded(.up)
    }

    private static let fillerCharacters = CharacterSet(charactersIn: "\u{200B}\u{2060}")
    private static let specialWhitespace = CharacterSet(charactersIn: "\t\u{000B}")
    private static let nonASCIIOrTab: CharacterSet = {
        var ascii = CharacterSet(charactersIn: UnicodeScalar(0)...UnicodeScalar(0x7F))
        ascii.remove(charactersIn: "\t")
        return ascii.inverted
    }()

    /// Whether `s` needs `TextAreaContainer`'s non-rectangular layout path at
    /// container width `line` and `available` (width minus line-fragment
    /// padding). TextKit 2's simple rectangular path skips line breaks at
    /// U+000B, ignores paragraph indents for tabs, and strands hidden fillers
    /// beside a cluster or box wider than `available`; when none of those
    /// apply, staying rectangular keeps TextKit 2's fast path and correct
    /// mixed-run line heights on iOS 26.
    func needsLineWidening(in s: NSAttributedString, line: CGFloat, available: CGFloat) -> Bool {
        guard s.length > 0, available.isFinite, available > 0 else { return false }
        if let cached = wideningCache, s === observedStorage, cached.line == line, cached.available == available {
            return cached.needed
        }
        let needed = computeNeedsLineWidening(in: s, line: line, available: available)
        if s === observedStorage { wideningCache = (line, available, needed) }
        return needed
    }

    private func computeNeedsLineWidening(in s: NSAttributedString, line: CGFloat, available: CGFloat) -> Bool {
        let n = s.length, all = NSRange(location: 0, length: n)
        let text = s.string as NSString
        var search = all
        while search.length > 0 {
            let hit = text.rangeOfCharacter(from: Self.specialWhitespace, options: [], range: search)
            if hit.location == NSNotFound { break }
            if text.character(at: hit.location) == 0x0B { return true }
            if let style = s.attribute(.paragraphStyle, at: hit.location, effectiveRange: nil) as? NSParagraphStyle,
               style.firstLineHeadIndent > 0 || style.headIndent > 0 {
                return true
            }
            let next = NSMaxRange(hit)
            search = NSRange(location: next, length: n - next)
        }
        guard s.hidesSource(in: all) || text.rangeOfCharacter(from: Self.fillerCharacters).location != NSNotFound else {
            return false
        }
        var needed = false
        var measuredClusters = 0
        let clusterBudget = 256
        s.enumerateAttributes(in: all) { attrs, run, stop in
            if attrs[.markupHidden] != nil { return }
            let style = attrs[.paragraphStyle] as? NSParagraphStyle
            let firstIndent = style?.firstLineHeadIndent ?? 0
            let headIndent = style?.headIndent ?? 0
            if attrs[.markupTask] != nil {
                guard s.taskRange(at: run.location)?.location == run.location else { return }
                let indent = (run.location == 0 || TextEngine.paragraphBreak(text.character(at: run.location - 1))) ? firstIndent : headIndent
                let face = AtomAttachment.font(attrs)
                if indent + TaskBoxAttachment.bounds(for: face).width.rounded(.up) > available {
                    needed = true; stop.pointee = true
                }
                return
            }
            if let atom = attrs[.markupAtom] as? MarkupAtom {
                guard s.atomRange(at: run.location)?.location == run.location else { return }
                let indent = (run.location == 0 || TextEngine.paragraphBreak(text.character(at: run.location - 1))) ? firstIndent : headIndent
                let face = AtomAttachment.font(attrs)
                if indent + AtomAttachment.bounds(AtomAttachment(atom).width(face), face: face, line: line).width.rounded(.up) > available {
                    needed = true; stop.pointee = true
                }
                return
            }
            let room = available - max(firstIndent, headIndent)
            let face = AtomAttachment.font(attrs)
            let kern = max(0, (attrs[.kern] as? NSNumber).map { CGFloat($0.doubleValue) } ?? 0)
            let asciiBound = ceil(max(CTFontGetBoundingBox(face as CTFont).width, face.pointSize * 2) + kern)
            let measureAll = room <= 0 || asciiBound > room
            let runEnd = NSMaxRange(run)
            var at = run.location
            while at < runEnd {
                if !measureAll {
                    let hit = text.rangeOfCharacter(from: Self.nonASCIIOrTab, options: [], range: NSRange(location: at, length: runEnd - at))
                    if hit.location == NSNotFound { break }
                    at = hit.location
                }
                let unit = text.character(at: at)
                if TextEngine.forcedBreak(unit) || unit == 0x200B || unit == 0x2060 {
                    at += 1; continue
                }
                let cluster = text.rangeOfComposedCharacterSequence(at: at)
                var start = cluster.location
                while start < at {
                    let ch = text.character(at: start)
                    if s.attribute(.markupHidden, at: start, effectiveRange: nil) != nil
                        || s.attribute(.markupAtom, at: start, effectiveRange: nil) != nil
                        || s.attribute(.markupTask, at: start, effectiveRange: nil) != nil
                        || ch == 0x200B || ch == 0x2060 {
                        start += 1
                    } else {
                        break
                    }
                }
                let end = NSMaxRange(cluster)
                let visible = NSRange(location: start, length: end - start)
                let clusterIndent = (start == 0 || TextEngine.paragraphBreak(text.character(at: start - 1))) ? firstIndent : headIndent
                if clusterIndent >= available {
                    needed = true; stop.pointee = true; return
                }
                measuredClusters += 1
                if measuredClusters > clusterBudget {
                    needed = true; stop.pointee = true; return
                }
                let shown = CGFloat(CTLineGetTypographicBounds(CTLineCreateWithAttributedString(s.attributedSubstring(from: visible)), nil, nil, nil))
                if clusterIndent + shown.rounded(.up) > available {
                    needed = true; stop.pointee = true; return
                }
                at = max(at + 1, end)
            }
        }
        return needed
    }

    /// The `[` of the link whose destination is `run`.
    static func opener(of run: NSRange, in s: NSAttributedString) -> NSRange? {
        guard let n = s.attribute(.markupHidden, at: run.location, effectiveRange: nil) as? Int else { return nil }
        var found: NSRange?
        s.enumerateAttribute(.markupOpener, in: NSRange(location: 0, length: run.location), options: .reverse) { value, range, stop in
            if value as? Int == n { found = range; stop.pointee = true }
        }
        return found
    }
}
