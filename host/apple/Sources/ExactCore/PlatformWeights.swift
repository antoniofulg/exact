// CSS `font-weight` on a platform face (LLP 1019 §13 D11): UIKit's and
// AppKit's named weights at CSS's hundreds, the `wght` axis between them.
import Foundation
import CoreText
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

extension TextEngine {
    /// The named weights at CSS 100, 200 … 900.
    package static let namedWeights: [PlatformFont.Weight] = [.ultraLight, .thin, .light, .regular, .medium, .semibold, .bold, .heavy, .black]

    /// The named weight a CSS weight starts from: below 200 ultra light,
    /// from 900 black.
    package static func namedWeight(_ weight: Int) -> PlatformFont.Weight { namedWeights[min(max(weight / 100, 1), 9) - 1] }

    /// CSS `font-weight` on a platform face, `named` making the face at a
    /// hundred's named weight. At each hundred it is the named instance
    /// itself, as a UIKit (AppKit) app draws it: `600` is San Francisco's
    /// semibold at `wght` 590, where Chrome and WebKit set 600 (Charlie,
    /// 2026-10-24: "more concerned with trying to look like UIKit by
    /// default"). Between two hundreds each axis runs linearly from one named
    /// instance's value to the next (SF Mono's `YAXS` moves with its
    /// `wght`), so a transition is continuous and comes to rest on a named
    /// instance; below 100 `wght` runs from the axis minimum at 1, above 900
    /// to its maximum at 1000. A face without the axis steps.
    package static func cssWeight(_ weight: Int, size: CGFloat, named: (Int) -> PlatformFont) -> PlatformFont {
        let index = min(max(weight / 100, 1), 9) - 1, stop = (index + 1) * 100
        let low = named(stop)
        guard weight != stop, let from = wght(low) else { return low }
        let start = variation(low)
        var axes = start
        if weight < stop || index == namedWeights.count - 1 {
            let end = weight < stop ? from.min : from.max
            let t = weight < stop ? CGFloat(stop - weight) / CGFloat(stop - 1) : CGFloat(weight - stop) / 100
            axes[wghtTag] = from.value + (end - from.value) * t
        } else {
            let next = named(stop + 100)
            guard wght(next) != nil else { return low }
            let t = CGFloat(weight - stop) / 100
            for (tag, to) in variation(next) { if let a = axes[tag] { axes[tag] = a + (to - a) * t } }
        }
        guard axes != start else { return low }
        let d = CTFontDescriptorCreateWithAttributes([kCTFontVariationAttribute: axes.mapValues { $0 as NSNumber }] as CFDictionary)
        return CTFontCreateCopyWithAttributes(low as CTFont, size, nil, d) as PlatformFont
    }

    /// A platform generic at a named weight, as UIKit (AppKit) makes it.
    static func namedSystemFace(size: CGFloat, weight w: PlatformFont.Weight, family: Int, italic: Bool) -> PlatformFont {
        var f = (family == 5 || family == 6)
            ? PlatformFont.monospacedSystemFont(ofSize: size, weight: w)
            : PlatformFont.systemFont(ofSize: size, weight: w)
        if family == 3 || family == 4 || family == 7 {
            #if canImport(UIKit)
            let design: UIFontDescriptor.SystemDesign = family == 7 ? .rounded : .serif
            if let d = f.fontDescriptor.withDesign(design) { f = UIFont(descriptor: d, size: size) }
            #else
            let design: NSFontDescriptor.SystemDesign = family == 7 ? .rounded : .serif
            if let d = f.fontDescriptor.withDesign(design), let designed = NSFont(descriptor: d, size: size) { f = designed }
            #endif
        }
        // A declared stack is drawn from its real descriptors (`font(size:weight:family:…)`).
        // This trait resolver is only for a platform generic, never a shear
        // applied to custom bytes (LLP 1019 §5).
        if italic {
            #if canImport(UIKit)
            // Its bold trait kept: semibold and heavier would be regular italic.
            if let d = f.fontDescriptor.withSymbolicTraits(f.fontDescriptor.symbolicTraits.union(.traitItalic)) { f = UIFont(descriptor: d, size: size) }
            #else
            // AppKit's font manager is main's (LLP 1072 §8.1): a variant first
            // met while the owner thread measures is resolved there.
            let upright = f
            f = Owner.shared.callMain { NSFontManager.shared.convert(upright, toHaveTrait: .italicFontMask) }
            #endif
        }
        return f
    }

    /// The CSS weight a platform face draws, the inverse of `cssWeight`
    /// through San Francisco's named instances: within 3 of one is its
    /// hundred (the other designs' differ by that much: SF Rounded's medium
    /// is 508), a value between two of them in proportion.
    /// Nil for a face without a `wght` axis.
    package static func cssWeight(of font: PlatformFont) -> Int? {
        guard let value = wght(font)?.value else { return nil }
        let stops = systemStops
        if let i = stops.firstIndex(where: { abs($0 - value) <= 3 }) { return (i + 1) * 100 }
        guard let i = stops.firstIndex(where: { $0 > value }) else { return 900 }
        guard i > 0 else { return 1 + Int((max(value - 1, 0) / (stops[0] - 1) * 99).rounded()) }
        return i * 100 + Int(((value - stops[i - 1]) / (stops[i] - stops[i - 1]) * 100).rounded())
    }

    private static let wghtTag = 0x77676874 as NSNumber // 'wght'

    /// San Francisco's `wght` at each named weight, which Bold Text moves on iOS and tvOS. watchOS has no Bold Text
    /// reading outside a SwiftUI view's environment (UIKit's `isBoldTextEnabled` is unavailable there), so a watch
    /// keeps the one table, as the Mac does.
    #if canImport(UIKit) && !os(watchOS)
    private static let stopsLock = NSLock()
    private static var cachedStops: [Bool: [CGFloat]] = [:]
    static var systemStops: [CGFloat] {
        let bold = UIAccessibility.isBoldTextEnabled
        stopsLock.lock()
        if let kept = cachedStops[bold] { stopsLock.unlock(); return kept }
        stopsLock.unlock()
        let computed = namedWeights.map { wght(PlatformFont.systemFont(ofSize: 17, weight: $0))?.value ?? 400 }
        stopsLock.lock()
        cachedStops[bold] = computed
        stopsLock.unlock()
        return computed
    }
    #else
    static let systemStops: [CGFloat] = namedWeights.map { wght(PlatformFont.systemFont(ofSize: 17, weight: $0))?.value ?? 400 }
    #endif

    /// One variation axis of a face: its tag, range and default.
    package struct Axis: Equatable {
        package let tag: UInt32, min: CGFloat, initial: CGFloat, max: CGFloat
    }

    /// A face's variation axes, read from its `fvar` table
    /// (https://learn.microsoft.com/typography/opentype/spec/fvar), each value
    /// cut to four decimals as Core Text reports it (Skia's 0.47999 is its
    /// 0.4799). Core Text builds every axis's localized name to answer
    /// `CTFontCopyVariationAxes`: for the control font and the nine system
    /// weights that was 13 ms of a 21 ms boot on an iPhone 17 Pro Max. A face
    /// whose table is missing, or is not a version 1 table laid out as the
    /// specification says, is asked Core Text.
    package static func axes(_ font: PlatformFont) -> [Axis] {
        guard let table = CTFontCopyTable(font as CTFont, CTFontTableTag(kCTFontTableFvar), []).map({ [UInt8]($0 as Data) }),
              table.count >= 16 else { return namedAxes(font) }
        func u16(_ at: Int) -> Int { Int(table[at]) << 8 | Int(table[at + 1]) }
        func u32(_ at: Int) -> UInt32 { UInt32(u16(at)) << 16 | UInt32(u16(at + 2)) }
        func fixed(_ at: Int) -> CGFloat { (CGFloat(Int32(bitPattern: u32(at))) / 65536 * 10000).rounded(.towardZero) / 10000 }
        let first = u16(4), count = u16(8), size = u16(10)
        guard u16(0) == 1, size >= 20, first >= 16, first + count * size <= table.count else { return namedAxes(font) }
        return (0..<count).map { i in
            let at = first + i * size
            return Axis(tag: u32(at), min: fixed(at + 4), initial: fixed(at + 8), max: fixed(at + 12))
        }
    }

    /// The same from `CTFontCopyVariationAxes`.
    package static func namedAxes(_ font: PlatformFont) -> [Axis] {
        (CTFontCopyVariationAxes(font as CTFont) as? [[CFString: Any]] ?? []).compactMap { axis in
            guard let tag = (axis[kCTFontVariationAxisIdentifierKey] as? NSNumber)?.uint32Value,
                  let low = (axis[kCTFontVariationAxisMinimumValueKey] as? NSNumber)?.doubleValue,
                  let high = (axis[kCTFontVariationAxisMaximumValueKey] as? NSNumber)?.doubleValue,
                  let initial = (axis[kCTFontVariationAxisDefaultValueKey] as? NSNumber)?.doubleValue else { return nil }
            return Axis(tag: tag, min: CGFloat(low), initial: CGFloat(initial), max: CGFloat(high))
        }
    }

    /// Every axis of a face at its value, its default where the instance sets none.
    private static func variation(_ font: PlatformFont) -> [NSNumber: CGFloat] {
        var values: [NSNumber: CGFloat] = [:]
        for axis in axes(font) { values[axis.tag as NSNumber] = axis.initial }
        for (tag, value) in CTFontCopyVariation(font as CTFont) as? [NSNumber: NSNumber] ?? [:] { values[tag] = CGFloat(value.doubleValue) }
        return values
    }

    /// A face's `wght` (its axis default where the instance sets none) and
    /// the axis's range; nil without the axis. Kept per font object, which is
    /// immutable: measuring controls asks for the same face on every commit.
    private static func wght(_ font: PlatformFont) -> (value: CGFloat, min: CGFloat, max: CGFloat)? {
        wghtLock.lock()
        let kept = wghtKept.object(forKey: font)
        wghtLock.unlock()
        if let kept { return kept.wght }
        let wght = readWght(font)
        wghtLock.lock()
        wghtKept.setObject(KeptWght(wght), forKey: font)
        wghtLock.unlock()
        return wght
    }
    private final class KeptWght {
        let wght: (value: CGFloat, min: CGFloat, max: CGFloat)?
        init(_ wght: (value: CGFloat, min: CGFloat, max: CGFloat)?) { self.wght = wght }
    }
    /// Gone with its font; the main and owner threads both measure.
    private static let wghtKept = NSMapTable<PlatformFont, KeptWght>.weakToStrongObjects()
    private static let wghtLock = NSLock()
    private static func readWght(_ font: PlatformFont) -> (value: CGFloat, min: CGFloat, max: CGFloat)? {
        let tag = wghtTag.uint32Value
        guard let axis = axes(font).first(where: { $0.tag == tag }) else { return nil }
        let set = (CTFontCopyVariation(font as CTFont) as? [NSNumber: NSNumber])?[wghtTag]?.doubleValue
        return (set.map { CGFloat($0) } ?? axis.initial, axis.min, axis.max)
    }
}
