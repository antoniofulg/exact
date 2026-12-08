// One content owner's update (LLP 1123 D2) in the kernel's wire form (`OwnerUpdate::encode`), which `exact_host_covers`
// kind 21 carries: each Apple host fills it from its own toolkit (`OwnerUpdateIOS`, `OwnerUpdateMac`) and this encodes it
// once, so the two cannot drift from the kernel's order.
import CoreGraphics
import Foundation

package struct OwnerUpdateWire: Equatable {
    /// Lengths on the four edges, physical.
    package struct Edges: Equatable {
        package var top: CGFloat, right: CGFloat, bottom: CGFloat, left: CGFloat
        package init(top: CGFloat, right: CGFloat, bottom: CGFloat, left: CGFloat) {
            (self.top, self.right, self.bottom, self.left) = (top, right, bottom, left)
        }
        package static let zero = Edges(top: 0, right: 0, bottom: 0, left: 0)
    }

    /// A native view whose raw safe area a box can read (D9): its identity and generation, its insets in its own
    /// coordinates and its frame in its window's, each `nil` while it is out of a window.
    package struct Target: Equatable {
        package var id: UInt64, generation: UInt64, insets: Edges?, frame: CGRect?
        package init(id: UInt64, generation: UInt64 = 1, insets: Edges?, frame: CGRect?) {
            (self.id, self.generation, self.insets, self.frame) = (id, generation, insets, frame)
        }
    }

    /// One of Exact's writes to the owner's view or controller and its effect (D11).
    package struct Contribution: Equatable {
        package var node: UInt32, operation: UInt8, effect: Edges
        package init(node: UInt32, operation: UInt8, effect: Edges) { (self.node, self.operation, self.effect) = (node, operation, effect) }
    }

    /// The owner's margins (D8): its root view's and a plain view's, the system minimum and the readable width, and
    /// its window's corners (D10), each `nil` where the toolkit has none, as AppKit has none of the last three.
    package struct Margins: Equatable {
        package var root: Edges, plain: Edges, minimum: Edges?, readableWidth: CGFloat?, corners: Corners?
        package init(root: Edges, plain: Edges, minimum: Edges?, readableWidth: CGFloat?, corners: Corners? = nil) {
            (self.root, self.plain, self.minimum, self.readableWidth, self.corners) = (root, plain, minimum, readableWidth, corners)
        }
    }

    /// An enclosing corner container's origin, size (in window coordinates), and corner radii,
    /// top left, top right, bottom right, bottom left.
    package struct Corners: Equatable {
        package var origin: CGPoint, size: CGSize, radii: [CGFloat]
        package init(origin: CGPoint = .zero, size: CGSize, radii: [CGFloat]) {
            (self.origin, self.size, self.radii) = (origin, size, radii)
        }
    }

    package enum Keyboard: Equatable {
        case unreported, dismissed
        case shown(frame: CGRect, docked: Bool)
    }

    package struct Fold: Equatable {
        package var cols: UInt8, rows: UInt8, rects: [CGRect]
        package init(cols: UInt8, rows: UInt8, rects: [CGRect]) { (self.cols, self.rows, self.rects) = (cols, rows, rects) }
    }

    package struct BarRegion: Equatable {
        package var distance: CGFloat, start: CGFloat, end: CGFloat
        package init(distance: CGFloat, start: CGFloat, end: CGFloat) { (self.distance, self.start, self.end) = (distance, start, end) }
    }

    /// The owner's chrome (D6): UIKit's vertical bar edge and sidebar availability, AppKit's auxiliary areas beside the
    /// screen's camera housing in the owner's space, and tvOS's overscan compensation by its raw value, each `nil` where
    /// the toolkit has none.
    package struct Chrome: Equatable {
        package var verticalBarEdge: Int?, sidebarAvailable: Bool?, auxiliaryTopLeft: CGRect?, auxiliaryTopRight: CGRect?
        package var overscan: Int?
        package init(verticalBarEdge: Int?, sidebarAvailable: Bool?, auxiliaryTopLeft: CGRect? = nil, auxiliaryTopRight: CGRect? = nil, overscan: Int? = nil) {
            (self.verticalBarEdge, self.sidebarAvailable) = (verticalBarEdge, sidebarAvailable)
            (self.auxiliaryTopLeft, self.auxiliaryTopRight, self.overscan) = (auxiliaryTopLeft, auxiliaryTopRight, overscan)
        }
    }

    package struct Region: Equatable {
        package var id: UInt64, kind: UInt8, frame: CGRect, margins: Edges, active: Bool
        package init(id: UInt64, kind: UInt8, frame: CGRect, margins: Edges, active: Bool) {
            (self.id, self.kind, self.frame, self.margins, self.active) = (id, kind, frame, margins, active)
        }
    }

    /// UIKit's `UITrackingLayoutGuide` near/away edge state for a keyboard (D6, D7).
    package struct KeyboardTracking: Equatable {
        package var near: [Bool], away: [Bool]
        package init(near: [Bool], away: [Bool]) { (self.near, self.away) = (near, away) }
    }

    /// Native insets and guides of one scroller in its own coordinates (D6, D14).
    package struct ScrollGeometry: Equatable {
        package var adjustedContentInset: Edges, frameLayoutGuide: CGRect, contentLayoutGuide: CGRect
        package init(adjustedContentInset: Edges, frameLayoutGuide: CGRect, contentLayoutGuide: CGRect) {
            (self.adjustedContentInset, self.frameLayoutGuide, self.contentLayoutGuide) = (adjustedContentInset, frameLayoutGuide, contentLayoutGuide)
        }
    }

    package struct ScrollFact: Equatable {
        package var view: UInt32, geometry: ScrollGeometry
        package init(view: UInt32, geometry: ScrollGeometry) { (self.view, self.geometry) = (view, geometry) }
    }

    package struct ConsumedBand: Equatable {
        package var view: UInt32, edges: Edges
        package init(view: UInt32, edges: Edges) { (self.view, self.edges) = (view, edges) }
    }

    package var band: Edges?
    package var contributions: [Contribution] = []
    /// The owner's containment ancestry, its own controller or view first, each with the kernel's `Kind::bit`s.
    package var chain: [(target: Target, kinds: UInt8)] = []
    /// Relational targets by their index in the kernel's `Relation::ALL`.
    package var relations: [(relation: UInt8, target: Target)] = []
    package var margins: Margins?
    package var keyboard: Keyboard = .unreported
    package var segments: Fold?
    /// Top, right, bottom, left.
    package var barRegions: [BarRegion?] = [nil, nil, nil, nil]
    package var chrome: Chrome?
    package var windowMap: CGAffineTransform?
    package var configuration: UInt64?
    package var regions: [Region]?
    /// Where a paired search receives in the owner (LLP 1127.000 D2): the eligible search field's frame in the owner's
    /// block space, or `.some(nil)` where none is eligible; `nil` where no paired search receives there.
    package var paired: CGRect??
    /// Whether the owner holds the keyboard's editor, whose keyboard toolbars ride the keys (LLP 1123 D7).
    package var holdsEditor = false
    /// The owner view's bounds that `keyboard` was converted into, where reported (LLP 1123 D2, D7).
    package var bounds: CGSize?
    /// `UITrackingLayoutGuide` near/away edge state for this owner's keyboard (D6, D7).
    package var keyboardTracking: KeyboardTracking?
    /// Native insets and guides of scrollers inside this owner (D6, D14).
    package var scrollFacts: [ScrollFact] = []
    /// Side safe-area depth consumed by native list layouts inside this owner (D9, D14, D15).
    package var consumedBands: [ConsumedBand] = []

    package init() {}

    package static func == (a: Self, b: Self) -> Bool {
        a.band == b.band && a.contributions == b.contributions && a.margins == b.margins && a.keyboard == b.keyboard
            && a.segments == b.segments && a.barRegions == b.barRegions && a.chrome == b.chrome && a.windowMap == b.windowMap
            && a.configuration == b.configuration && a.regions == b.regions && a.paired == b.paired && a.holdsEditor == b.holdsEditor
            && a.bounds == b.bounds && a.keyboardTracking == b.keyboardTracking && a.scrollFacts == b.scrollFacts
            && a.consumedBands == b.consumedBands
            && a.chain.map(\.target) == b.chain.map(\.target) && a.chain.map(\.kinds) == b.chain.map(\.kinds)
            && a.relations.map(\.relation) == b.relations.map(\.relation) && a.relations.map(\.target) == b.relations.map(\.target)
    }

    /// The kernel's encoding: the band after a presence byte, top, right, bottom, left, as `f32`s; the contributions
    /// after their count, each its node (`u32`), operation and effect; the chain after its count, each its target and
    /// kinds; the relations after theirs, each its relation and target; the margins after a presence byte, the root
    /// view's and a plain view's, then the minimum, the readable width and the window's corners (width, height and four
    /// radii), each after its own. The keyboard is a byte, 0 unreported,
    /// 1 dismissed or 2 shown, and a shown one's frame, x, y, width, height, and a docked byte. Then the segments,
    /// each edge's bar region, the chrome, its vertical bar edge, its sidebar's availability and its auxiliary areas each
    /// optional, the
    /// window map, its six terms in `CGAffineTransform`'s order, the configuration's identity (`u64`) and the reserved
    /// regions after their count, each its identity, kind, frame, margins and an active byte; then the paired search
    /// after a presence byte, its field after another, whether the owner holds the keyboard's editor, 0 or 1, and the
    /// owner view's bounds after a presence byte, width and height.
    package func encode() -> Data {
        var w = WireOut()
        w.optional(band) { $0.edges($1) }
        w.u32(UInt32(contributions.count))
        for c in contributions {
            w.u32(c.node)
            w.u8(c.operation)
            w.edges(c.effect)
        }
        w.targets(chain: chain, relations: relations)
        w.margins(margins)
        w.keyboard(keyboard)
        w.optional(segments) { w, fold in
            w.u8(fold.cols)
            w.u8(fold.rows)
            fold.rects.forEach { w.rect($0) }
        }
        for region in barRegions {
            w.optional(region) { w, r in [r.distance, r.start, r.end].forEach { w.f32($0) } }
        }
        w.chrome(chrome)
        w.windowMap(windowMap)
        w.optional(configuration) { $0.u64($1) }
        w.regions(regions)
        w.optional(paired) { w, field in w.optional(field) { $0.rect($1) } }
        w.u8(holdsEditor ? 1 : 0)
        w.optional(bounds) { w, s in w.f32(s.width); w.f32(s.height) }
        if keyboardTracking != nil || !scrollFacts.isEmpty || !consumedBands.isEmpty {
            w.keyboardTracking(keyboardTracking)
            w.scrollFacts(scrollFacts)
            w.consumedBands(consumedBands)
        }
        return w.out
    }

    /// A target in the kernel's wire form: its id and generation (`u64` each), its insets after a presence byte,
    /// top, right, bottom, left, and its frame after one, x, y, width, height.
    package static func encode(target t: Target) -> Data {
        var out = Data()
        func u64(_ v: UInt64) { withUnsafeBytes(of: v.littleEndian) { out.append(contentsOf: $0) } }
        func f32s(_ values: [CGFloat]) {
            for v in values { withUnsafeBytes(of: Float(v).bitPattern.littleEndian) { out.append(contentsOf: $0) } }
        }
        u64(t.id)
        u64(t.generation)
        out.append(t.insets == nil ? 0 : 1)
        if let i = t.insets { f32s([i.top, i.right, i.bottom, i.left]) }
        out.append(t.frame == nil ? 0 : 1)
        if let f = t.frame { f32s([f.minX, f.minY, f.width, f.height]) }
        return out
    }
}

/// The session's update (LLP 1123 D2) in the kernel's wire form (`SessionUpdate::encode`), which `exact_host_covers`
/// kind 29 carries: what the host reports of the session view, in the document's space, which the boxes outside every
/// owner read.
package struct SessionUpdateWire: Equatable {
    package var band: OwnerUpdateWire.Edges = .zero
    package var chain: [(target: OwnerUpdateWire.Target, kinds: UInt8)] = []
    package var relations: [(relation: UInt8, target: OwnerUpdateWire.Target)] = []
    package var keyboard: OwnerUpdateWire.Keyboard = .unreported
    /// The keyboard policy (`interactive-widget`), in the kernel's `KeyboardPolicy::ALL` order; `nil` reports none.
    package enum KeyboardPolicy: UInt8 { case resizesContent, resizesVisual, overlaysContent }
    package var keyboardPolicy: KeyboardPolicy?
    package var windowMap: CGAffineTransform?
    package var configuration: UInt64?
    package var regions: [OwnerUpdateWire.Region]?
    /// The session's margins (LLP 1123 D13, "The session's margins"): the view's safe-area inset on each edge D1's
    /// fitting sets the page's area in by.
    package var margins: OwnerUpdateWire.Edges = .zero
    package var chrome: OwnerUpdateWire.Chrome?
    package var ownerMargins: OwnerUpdateWire.Margins?
    package var keyboardTracking: OwnerUpdateWire.KeyboardTracking?
    package var scrollFacts: [OwnerUpdateWire.ScrollFact] = []

    package init() {}

    package static func == (a: Self, b: Self) -> Bool {
        a.band == b.band && a.keyboard == b.keyboard && a.keyboardPolicy == b.keyboardPolicy && a.windowMap == b.windowMap
            && a.configuration == b.configuration && a.regions == b.regions && a.margins == b.margins
            && a.chrome == b.chrome && a.ownerMargins == b.ownerMargins && a.keyboardTracking == b.keyboardTracking
            && a.scrollFacts == b.scrollFacts
            && a.chain.map(\.target) == b.chain.map(\.target) && a.chain.map(\.kinds) == b.chain.map(\.kinds)
            && a.relations.map(\.relation) == b.relations.map(\.relation) && a.relations.map(\.target) == b.relations.map(\.target)
    }

    /// The kernel's encoding: the band, top, right, bottom, left; the targets and the keyboard as an owner update's;
    /// the policy, a byte, 0 for none and else 1 more than its index; the window map, the configuration and the
    /// reserved regions as an owner update's; the margins, top, right, bottom, left; then optional trailing chrome,
    /// owner margins, keyboard tracking, and scroll facts when any is populated.
    package func encode() -> Data {
        var w = WireOut()
        w.edges(band)
        w.targets(chain: chain, relations: relations)
        w.keyboard(keyboard)
        w.u8(keyboardPolicy.map { $0.rawValue + 1 } ?? 0)
        w.windowMap(windowMap)
        w.optional(configuration) { $0.u64($1) }
        w.regions(regions)
        w.edges(margins)
        if chrome != nil || ownerMargins != nil || keyboardTracking != nil || !scrollFacts.isEmpty {
            w.chrome(chrome)
            w.margins(ownerMargins)
            w.keyboardTracking(keyboardTracking)
            w.scrollFacts(scrollFacts)
        }
        return w.out
    }
}

/// The kernel's wire form's pieces that an owner's update and the session's share, little-endian, lengths as `f32`s.
struct WireOut {
    var out = Data()
    mutating func u8(_ v: UInt8) { out.append(v) }
    mutating func u32(_ v: UInt32) { withUnsafeBytes(of: v.littleEndian) { out.append(contentsOf: $0) } }
    mutating func u64(_ v: UInt64) { withUnsafeBytes(of: v.littleEndian) { out.append(contentsOf: $0) } }
    mutating func f32(_ v: CGFloat) { u32(Float(v).bitPattern) }
    mutating func edges(_ e: OwnerUpdateWire.Edges) { [e.top, e.right, e.bottom, e.left].forEach { f32($0) } }
    mutating func rect(_ r: CGRect) { [r.minX, r.minY, r.width, r.height].forEach { f32($0) } }
    /// A presence byte, then `value` as `each` writes it.
    mutating func optional<T>(_ value: T?, _ each: (inout WireOut, T) -> Void) {
        u8(value == nil ? 0 : 1)
        if let value { each(&self, value) }
    }
    /// The chain after its count, each its target and kinds; the relations after theirs, each its relation and target.
    mutating func targets(chain: [(target: OwnerUpdateWire.Target, kinds: UInt8)], relations: [(relation: UInt8, target: OwnerUpdateWire.Target)]) {
        u32(UInt32(chain.count))
        for entry in chain {
            out.append(OwnerUpdateWire.encode(target: entry.target))
            u8(entry.kinds)
        }
        u32(UInt32(relations.count))
        for r in relations {
            u8(r.relation)
            out.append(OwnerUpdateWire.encode(target: r.target))
        }
    }
    /// A byte, 0 unreported, 1 dismissed or 2 shown, and a shown one's frame and a docked byte.
    mutating func keyboard(_ keyboard: OwnerUpdateWire.Keyboard) {
        switch keyboard {
        case .unreported: u8(0)
        case .dismissed: u8(1)
        case .shown(let frame, let docked):
            u8(2)
            rect(frame)
            u8(docked ? 1 : 0)
        }
    }
    /// Its six terms in `CGAffineTransform`'s order, after a presence byte.
    mutating func windowMap(_ map: CGAffineTransform?) { optional(map) { w, m in [m.a, m.b, m.c, m.d, m.tx, m.ty].forEach { w.f32($0) } } }
    mutating func margins(_ m: OwnerUpdateWire.Margins?) {
        optional(m) { w, m in
            w.edges(m.root)
            w.edges(m.plain)
            w.optional(m.minimum) { $0.edges($1) }
            w.optional(m.readableWidth) { $0.f32($1) }
            if let c = m.corners {
                if c.origin == .zero {
                    w.u8(1)
                    ([c.size.width, c.size.height] + c.radii).forEach { w.f32($0) }
                } else {
                    w.u8(2)
                    ([c.origin.x, c.origin.y, c.size.width, c.size.height] + c.radii).forEach { w.f32($0) }
                }
            } else {
                w.u8(0)
            }
        }
    }
    mutating func chrome(_ c: OwnerUpdateWire.Chrome?) {
        optional(c) { w, c in
            w.optional(c.verticalBarEdge) { $0.u8(UInt8($1)) }
            w.optional(c.sidebarAvailable) { $0.u8($1 ? 1 : 0) }
            w.optional(c.auxiliaryTopLeft) { $0.rect($1) }
            w.optional(c.auxiliaryTopRight) { $0.rect($1) }
            w.optional(c.overscan) { $0.u8(UInt8($1)) }
        }
    }
    mutating func keyboardTracking(_ t: OwnerUpdateWire.KeyboardTracking?) {
        optional(t) { w, t in
            for b in t.near { w.u8(b ? 1 : 0) }
            for b in t.away { w.u8(b ? 1 : 0) }
        }
    }
    mutating func scrollFacts(_ facts: [OwnerUpdateWire.ScrollFact]) {
        u32(UInt32(facts.count))
        for f in facts {
            u32(f.view)
            edges(f.geometry.adjustedContentInset)
            rect(f.geometry.frameLayoutGuide)
            rect(f.geometry.contentLayoutGuide)
        }
    }
    mutating func consumedBands(_ bands: [OwnerUpdateWire.ConsumedBand]) {
        u32(UInt32(bands.count))
        for b in bands {
            u32(b.view)
            edges(b.edges)
        }
    }
    /// After a presence byte and their count, each its identity, kind, frame, margins and an active byte.
    mutating func regions(_ regions: [OwnerUpdateWire.Region]?) {
        optional(regions) { w, regions in
            w.u32(UInt32(regions.count))
            for r in regions {
                w.u64(r.id)
                w.u8(r.kind)
                w.rect(r.frame)
                w.edges(r.margins)
                w.u8(r.active ? 1 : 0)
            }
        }
    }
}
