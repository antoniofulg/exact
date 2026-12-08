// @ref LLP 1115.002 D4 — the bar's list separator stands on the divider
// between the list's column and the detail's pane, or is not in the bar.
// AppKit lays an `NSTrackingSeparatorToolbarItem` out after the window's
// title and the items before it, and ahead of the items after it. Where
// either side needs more room than its pane has, it puts the separator off
// the divider and draws it there as a line of its own (a plain AppKit split
// does the same on macOS 27, where the title alone keeps 160 points). The
// list's column keeps AppKit's 200-point minimum, so the list's buttons that
// do not fit before the divider move past it, the last first, ahead of the
// detail's; where the title alone reaches past the divider, the items after
// the separator push it back, or no frame shows where the title puts it, a
// space stands in for it. Where AppKit put it is read from the items beside
// it: neither the separator nor the title's box is an accessibility element,
// and no public API gives their frames (the title's element is its text,
// which its box outgrows).
#if os(macOS)
import AppKit

/// The bar's list separator: where it was composed, and what each placement of it was measured to do.
struct ListSeparator {
    /// AppKit's tracking separator item is 9 points wide, its line in the middle (macOS 27).
    static let width: CGFloat = 9
    /// AppKit's space is 8 points wide, and a flexible space no narrower (macOS 27).
    static let spaceWidth: CGFloat = 8
    /// Rounding between the divider's middle and the separator's.
    static let tolerance: CGFloat = 0.5

    /// The bar's order as composed, the separator after the list's buttons.
    let composed: [NSToolbarItem.Identifier]
    /// In `composed`: the list's buttons AppKit lays out against the separator, which stands at `run.upperBound`.
    let run: Range<Int>
    /// An item follows the separator directly: a space keeps the list's buttons moved past it apart from it.
    let spaced: Bool
    /// What the measurements were made of; nil until the bar is measured.
    var basis: Basis?
    /// Indexed by how many of the list's buttons stay before the separator.
    var measured: [Measured]
    /// Placements whose accessibility children still did not match the bar after a reread turn,
    /// at the `(divider, width)` where they failed, so a cleared separator is not tried again
    /// until the divider, width, or basis changes.
    var unreadable: (divider: CGFloat, width: CGFloat, placements: Set<Int>)?
    /// How many of the list's buttons stay before the separator; nil while a space stands in for it.
    var kept: Int?

    /// What AppKit did with the separator with so many of the list's buttons before it: the most
    /// that any reading showed the items beside it to need.
    struct Measured {
        /// The separator's lead, in points from the bar's leading edge, to which the items before it push it.
        var past: CGFloat?
        /// The least divider lead at which the items before the separator were found not to push it past.
        var fits: CGFloat?
        /// The room, in points from the bar's trailing edge, that the items after the separator took,
        /// and the items after it that were visible then: if any enters overflow, they may need less.
        var room: (need: CGFloat, visible: Set<NSToolbarItem.Identifier>)?
        /// Every item after the separator was clipped, at this detail-pane room and bar width:
        /// tried again once either the detail's pane or the window widens enough to unclip an item.
        var crowded: (pane: CGFloat, width: CGFloat)?
        /// While the separator was unread: the room the items after it took, the divider lead they
        /// would stand against it at, and the items after it that were visible then. Until the
        /// detail's pane is no wider than `room`, the divider reaches `after`, or an item enters
        /// overflow, no frame shows where the items before the separator put it.
        var unread: (room: CGFloat, after: CGFloat, visible: Set<NSToolbarItem.Identifier>)?
    }

    /// What AppKit lays the bar out from, besides the divider and the window's width.
    struct Basis: Equatable {
        /// What each item is drawn from; AppKit stretches a search item's field to the room it has.
        var faces: [NSToolbarItem.Identifier: Face]
        /// How many search interactions (Exact's or an app-added search item's) have ended. AppKit
        /// keeps a search field at its preferred width through one, and no public property says whether it still does.
        var searchesEnded: Int
        var title: String
        /// Where the list's column begins, after a sidebar.
        var columnLead: CGFloat
        var fullScreen: Bool
        var titleVisibility: NSWindow.TitleVisibility
        var toolbarStyle: NSWindow.ToolbarStyle
        var displayMode: NSToolbar.DisplayMode
    }

    /// What AppKit draws an item from, as Exact or the app set it. Not the item's frame: AppKit pads an
    /// item beside the tracking separator, and settles that padding over later turns (macOS 27).
    struct Face: Equatable {
        var title: String
        /// The item's label and possible labels while the bar's display mode shows labels; empty in `.iconOnly`.
        var label: String
        var possibleLabels: Set<String>
        var imageSize: CGSize?
        var bordered: Bool
        var viewWidth: CGFloat?
        var preferredWidth: CGFloat?
        var hidden: Bool
        var visibilityPriority: NSToolbarItem.VisibilityPriority
        /// AppKit leads the bar with a navigational item, ahead of the title.
        var navigational: Bool
        var indicator: Bool
        var representation: NSToolbarItemGroup.ControlRepresentation?
        var parts: [Face]
    }

    /// Where a reading found the separator.
    enum Reading: Equatable {
        case on
        case past(lead: CGFloat)
        case short(lead: CGFloat)
        /// Every item after the separator is clipped: only the overflow button remains there.
        case crowded
        /// No item before the separator says where it stands, and the items after it, which begin
        /// past spaces, leave it room: the window's title, which is not read, may push it past.
        /// `after` is the lead at which they would stand against it, nil with none shown.
        case unread(after: CGFloat?)
    }

    init(composed: [NSToolbarItem.Identifier], run: Range<Int>, spaced: Bool) {
        precondition(composed.indices.contains(run.upperBound) && composed[run.upperBound] == WindowToolbarHost.listSeparatorIdentifier)
        self.composed = composed
        self.run = run
        self.spaced = spaced
        measured = Array(repeating: Measured(), count: run.count + 1)
        kept = run.count
    }

    /// Whether `other` was composed from the same bar, so that this one's measurements are its.
    func composes(as other: ListSeparator) -> Bool {
        composed == other.composed && run == other.run && spaced == other.spaced
    }

    /// The bar's order: the separator after the list's first `kept` buttons, the rest
    /// past it and then a space; or a space in the separator's place.
    var arranged: [NSToolbarItem.Identifier] {
        var order = composed
        guard let kept else {
            order[run.upperBound] = .space
            return order
        }
        assert((0 ... run.count).contains(kept))
        let moved = Array(composed[run.lowerBound + kept ..< run.upperBound])
        let tail = moved + (moved.isEmpty || !spaced ? [] : [.space])
        order.replaceSubrange(run.lowerBound + kept ... run.upperBound, with: [WindowToolbarHost.listSeparatorIdentifier] + tail)
        return order
    }

    /// Drops cached after-separator bounds whose visible items are no longer all shown in the bar
    /// (some entered the overflow menu, so the remaining items may need less room).
    mutating func pruneVisible(_ visible: Set<NSToolbarItem.Identifier>) {
        for index in measured.indices {
            if let room = measured[index].room, !room.visible.isSubset(of: visible) { measured[index].room = nil }
            if let unread = measured[index].unread, !unread.visible.isSubset(of: visible) { measured[index].unread = nil }
        }
    }

    /// The most of the list's buttons the separator can follow and stand on a divider
    /// `divider` points from the leading edge of a bar `width` points wide, as far as the
    /// measurements tell, `ruledOut` aside; nil for none. Each button kept before the
    /// separator can only push it further along, and each moved past it only adds to the
    /// room after it. An unread placement waits for the items after the separator to fill
    /// the pane or for the divider to reach them, unless the items before it are found to fit.
    func placement(divider: CGFloat, width: CGFloat, ruledOut: Set<Int> = []) -> Int? {
        let lead = divider + Self.tolerance, room = width - divider + Self.tolerance
        let skipped = unreadable.flatMap { $0.divider == divider && $0.width == width ? $0.placements : nil } ?? []
        return (0 ... run.count).reversed().first { kept in
            !ruledOut.contains(kept) && !skipped.contains(kept)
                && !measured[...kept].contains { ($0.past ?? -.infinity) >= lead }
                && !measured[kept...].contains { ($0.room?.need ?? -.infinity) >= room }
                && !measured[kept...].contains { $0.crowded.map { $0.pane >= room && $0.width >= width } ?? false }
                && (fits(kept: kept, divider: divider)
                    || (measured[kept].unread.map { $0.room + 2 * Self.tolerance >= room || lead >= $0.after } ?? true))
        }
    }

    /// Rules out `kept` at `(divider, width)` after its accessibility reread failed, until an
    /// external layout input (`divider`, `width`, or `basis`) changes.
    mutating func recordUnreadable(kept: Int, divider: CGFloat, width: CGFloat) {
        if let current = unreadable, current.divider == divider, current.width == width {
            unreadable?.placements.insert(kept)
        } else {
            unreadable = (divider, width, [kept])
        }
        assert(placement(divider: divider, width: width) != kept, "an unreadable placement is ruled out at its divider and width")
    }

    /// Whether the items before the separator, with `kept` of the list's buttons, were found
    /// not to push it past a divider `divider` points from the bar's leading edge.
    func fits(kept: Int, divider: CGFloat) -> Bool {
        measured[kept...].contains { ($0.fits ?? .infinity) <= divider }
    }

    /// Records `reading` of the placement that keeps `kept` buttons, on a divider `divider`
    /// points from the leading edge of a bar `width` points wide. True when the separator
    /// stands on the divider; otherwise `placement` rules that placement out there. A crowded
    /// detail is tried again once its pane or the window is wider, and an unread separator
    /// once the items after it fill the pane, the divider reaches them, or those before it are found to fit.
    @discardableResult
    mutating func record(_ reading: Reading, kept: Int, divider: CGFloat, width: CGFloat,
                         visibleAfter: Set<NSToolbarItem.Identifier> = [],
                         recordFits: Bool = true) -> Bool {
        // The bounds `placement` compares with, computed as it computes them, so that no rounding keeps a placement in.
        let lead = divider + Self.tolerance, pane = width - divider + Self.tolerance
        switch reading {
        case .on:
            if recordFits { measured[kept].fits = min(measured[kept].fits ?? divider, divider) }
            return true
        case let .past(at):
            measured[kept].past = max(measured[kept].past ?? lead, at, lead)
        case let .short(at):
            let need = max(width - at, pane)
            measured[kept].room = measured[kept].room.map { $0.need > need ? $0 : (need, visibleAfter) } ?? (need, visibleAfter)
        case .crowded:
            assert(visibleAfter.isEmpty, "crowded means no item after the separator is visible")
            measured[kept].crowded = (pane: pane, width: width)
        case let .unread(after):
            // Neither side pushes a separator whose items before it fit: it stands on the divider.
            if fits(kept: kept, divider: divider) { return true }
            // Short of the pane by more than `placement` allows, whatever the rounding.
            let room = min(after.map { width - $0 } ?? 0, width - divider - 2 * Self.tolerance)
            measured[kept].unread = (room: room, after: max(after ?? .infinity, lead.nextUp), visible: visibleAfter)
        }
        assert(placement(divider: divider, width: width) != kept, "a reading off the divider rules its placement out")
        return false
    }
}

extension WindowToolbarHost {
    /// Composes the list's separator into `order`. A separator with no item before it and
    /// none after it, past spaces, places nothing, and on its divider draws nothing, so it
    /// is left out; otherwise it goes where it was last measured to stand while the composed
    /// bar is unchanged.
    func slotListSeparator() {
        guard let slot = order.firstIndex(of: Self.listSeparatorIdentifier) else {
            listSeparator = nil
            return
        }
        // AppKit leads the bar with a navigational item, ahead of the title.
        let sectionStart = order[..<slot].lastIndex(of: .sidebarTrackingSeparator).map { $0 + 1 } ?? 0
        let spaces: Set<NSToolbarItem.Identifier> = [.space, .flexibleSpace]
        let before = order[sectionStart ..< slot].filter { !spaces.contains($0) && composedItem($0)?.isNavigational != true }
        let after = order[(slot + 1)...].filter { composedItem($0)?.isNavigational != true }
        guard !before.isEmpty || after.contains(where: { !spaces.contains($0) }) else {
            order.remove(at: slot)
            listSeparator = nil
            return
        }
        var first = slot
        while bordersListSeparator(at: first - 1) { first -= 1 }
        let composed = ListSeparator(composed: order, run: first ..< slot, spaced: after.first.map { !spaces.contains($0) } ?? false)
        let separator = listSeparator.flatMap { $0.composes(as: composed) ? $0 : nil } ?? composed
        listSeparator = separator
        order = separator.arranged
    }

    private func composedItem(_ id: NSToolbarItem.Identifier) -> NSToolbarItem? {
        if id == Self.backIdentifier { return backItem }
        if id == Self.historyIdentifier { return historyItem }
        if let group = segments.item, group.itemIdentifier == id { return group }
        if let field = search.item, field.itemIdentifier == id { return field }
        return items.values.first { $0.itemIdentifier == id } ?? appItems.first { $0.itemIdentifier == id }
    }

    /// Whether `order[index]` is one of Exact's or the app's items that AppKit lays out against
    /// the separator: not navigational (those lead the bar) and not the centred tab group (which
    /// stays before its flexible space).
    private func bordersListSeparator(at index: Int) -> Bool {
        guard order.indices.contains(index) else { return false }
        let id = order[index]
        guard segments.item?.itemIdentifier != id else { return false }
        return composedItem(id).map { !$0.isNavigational } ?? false
    }

    /// After the bar's layout, a move of a divider, a change of the window's chrome or of an
    /// app's item, or the search field opening or closing. The bar is read once the run loop
    /// has delivered what moved it: a split view tells its delegate of a resize before it
    /// tells the separator.
    package func fitListSeparator() {
        guard !shadowing, listSeparator != nil else { return }
        // What moved the bar since a read was put off is read afresh.
        listSeparatorRereading = false
        guard !listSeparatorFitPending else { return }
        listSeparatorFitPending = true
        RunLoop.main.perform(inModes: [.common]) { [weak self] in self?.runListSeparatorFit() }
    }

    private func runListSeparatorFit() {
        let rereading = listSeparatorRereading
        (listSeparatorFitPending, listSeparatorRereading) = (false, false)
        // A fit asked for during this one reads the bar afresh instead.
        guard placeListSeparator(rereading: rereading), !listSeparatorFitPending else { return }
        (listSeparatorFitPending, listSeparatorRereading) = (true, true)
        // AppKit updates the bar's accessibility children a turn after its items' layout (macOS 27).
        DispatchQueue.main.async { [weak self] in self?.runListSeparatorFit() }
    }

    /// Reads where AppKit put the separator and places it where it stands on its divider.
    /// True to read the bar again a turn later, which `rereading` says this is: until then
    /// its accessibility children are not its items, and the bar is left as it is.
    func placeListSeparator(rereading: Bool,
                            readExtents: ((NSWindow) -> [NSToolbarItem.Identifier: ClosedRange<CGFloat>]?)? = nil) -> Bool {
        guard !shadowing, let window, let toolbar, window.toolbar === toolbar, toolbar.isVisible, var separator = listSeparator else { return false }
        guard toolbar.items.map(\.itemIdentifier) == order else {
            assertionFailure("the bar's items are not its order")
            return false
        }
        let extentsIn = readExtents ?? { [weak self] in self?.itemExtents(in: $0) }
        // AppKit's layout of the window can move the divider, and can let a batch land, whose
        // present composes the bar and asks for a fit of its own. Either supersedes this fit,
        // which so never compares a divider with items laid out against another.
        let titlebar = window.contentView?.superview
        titlebar?.layoutSubtreeIfNeeded()
        guard let divider = listDivider(in: window) else { return false }
        func superseded() -> Bool {
            let now = listDivider(in: window)
            guard listSeparator?.composes(as: separator) == true, listSeparator?.kept == separator.kept,
                  now?.lead == divider.lead, now?.columnLead == divider.columnLead else {
                fitListSeparator()
                return true
            }
            return false
        }
        guard !superseded() else { return false }
        let width = window.frame.width, shown = order
        let basis = listSeparatorBasis(in: window, toolbar: toolbar, columnLead: divider.columnLead)
        let basisChanged = separator.basis != basis
        if basisChanged {
            separator.measured = Array(repeating: ListSeparator.Measured(), count: separator.run.count + 1)
            separator.unreadable = nil
        }
        separator.basis = basis
        if let unreadable = separator.unreadable, unreadable.divider != divider.lead || unreadable.width != width {
            separator.unreadable = nil
        }
        guard var extents = extentsIn(window) else {
            return unreadListSeparator(separator, rereading: rereading && !basisChanged, divider: divider.lead, width: width, in: toolbar)
        }
        separator.pruneVisible(Set(extents.keys))
        // Each round places the separator where the measurements say it stands on its divider and
        // reads it there. Found off it, the reading rules that placement out at this divider and width.
        var ruledOut = Set<Int>()
        let rounds = separator.run.count + 2
        for round in 1 ... rounds {
            let kept = separator.placement(divider: divider.lead, width: width, ruledOut: ruledOut)
            if kept != separator.kept {
                separator.kept = kept
                // Before AppKit's layout, whose present then composes this arrangement.
                listSeparator = separator
                order = separator.arranged
                applyOrder(to: toolbar)
                titlebar?.layoutSubtreeIfNeeded()
                guard !superseded() else { return false }
                // A newly applied arrangement gets a turn of its own for AppKit's accessibility children to catch up.
                guard let read = extentsIn(window) else {
                    return unreadListSeparator(separator, rereading: false, divider: divider.lead, width: width, in: toolbar)
                }
                extents = read
                separator.pruneVisible(Set(extents.keys))
            }
            guard let kept, let slot = order.firstIndex(of: Self.listSeparatorIdentifier) else { break }
            let reading = readListSeparator(at: slot, in: toolbar, divider: divider.lead, extents: extents)
            let visibleAfter = visibleItems(after: slot, in: toolbar, extents: extents)
            let recordFits = leadingItemsVisible(before: slot, in: toolbar, extents: extents)
            if separator.record(reading, kept: kept, divider: divider.lead, width: width,
                                visibleAfter: visibleAfter, recordFits: recordFits) { break }
            ruledOut.insert(kept)
            assert(round < rounds, "the list's separator stood off its divider in every place")
        }
        listSeparator = separator
        // A read a turn later follows a turn whose reorder could not be told to the elements.
        if order != shown || rereading { syncAccessibility() }
        return false
    }

    /// The bar's accessibility children are not its items, so where AppKit put the separator
    /// is unknown: the bar stays as it is for a read a turn later, and then, still unread,
    /// the failed placement is retained as unreadable at `(divider, width)` and the separator goes.
    /// True to read again.
    private func unreadListSeparator(_ separator: ListSeparator, rereading: Bool,
                                     divider: CGFloat, width: CGFloat, in toolbar: NSToolbar) -> Bool {
        var separator = separator
        if rereading {
            if let failed = separator.kept { separator.recordUnreadable(kept: failed, divider: divider, width: width) }
            separator.kept = nil
        }
        listSeparator = separator
        if separator.arranged != order {
            order = separator.arranged
            applyOrder(to: toolbar)
        }
        return !rereading
    }

    private func listSeparatorBasis(in window: NSWindow, toolbar: NSToolbar, columnLead: CGFloat) -> ListSeparator.Basis {
        let unsized: Set<NSToolbarItem.Identifier> = [.space, .flexibleSpace, Self.listSeparatorIdentifier]
        let showsLabels = toolbar.displayMode != .iconOnly
        var faces: [NSToolbarItem.Identifier: ListSeparator.Face] = [:]
        for item in toolbar.items where !unsized.contains(item.itemIdentifier) {
            faces[item.itemIdentifier] = listSeparatorFace(of: item, showsLabels: showsLabels)
        }
        return ListSeparator.Basis(
            faces: faces, searchesEnded: search.ended + appItemWatches.reduce(0) { $0 + $1.searchesEnded },
            title: window.title + "\n" + window.subtitle, columnLead: columnLead, fullScreen: window.styleMask.contains(.fullScreen),
            titleVisibility: window.titleVisibility, toolbarStyle: window.toolbarStyle, displayMode: toolbar.displayMode)
    }

    private func listSeparatorFace(of item: NSToolbarItem, showsLabels: Bool) -> ListSeparator.Face {
        let group = item as? NSToolbarItemGroup
        let searchItem = item as? NSSearchToolbarItem
        return ListSeparator.Face(
            title: item.title, label: showsLabels ? item.label : "",
            possibleLabels: showsLabels ? item.possibleLabels : [],
            imageSize: item.image?.size, bordered: item.isBordered,
            viewWidth: searchItem == nil ? item.view?.frame.width : nil, preferredWidth: searchItem?.preferredWidthForSearchField,
            hidden: !item.isShownInBar, visibilityPriority: item.visibilityPriority, navigational: item.isNavigational,
            indicator: (item as? NSMenuToolbarItem)?.showsIndicator ?? false,
            representation: group?.controlRepresentation, parts: group?.subitems.map { listSeparatorFace(of: $0, showsLabels: showsLabels) } ?? [])
    }

    /// Shown, non-navigational items after `slot` that are currently visible in the bar (not overflowed).
    private func visibleItems(after slot: Int, in toolbar: NSToolbar,
                              extents: [NSToolbarItem.Identifier: ClosedRange<CGFloat>]) -> Set<NSToolbarItem.Identifier> {
        let spaces: Set<NSToolbarItem.Identifier> = [.space, .flexibleSpace]
        return Set(toolbar.items[(slot + 1)...].compactMap { item in
            guard !item.isNavigational, item.isShownInBar, !spaces.contains(item.itemIdentifier),
                  extents[item.itemIdentifier] != nil else { return nil }
            return item.itemIdentifier
        })
    }

    /// Whether every shown navigational item in the bar and every shown non-space item
    /// in the list's section before `slot` is present in `extents` (not overflowed), so
    /// an `.on` reading genuinely bounds the un-overflowed items ahead of the separator.
    private func leadingItemsVisible(before slot: Int, in toolbar: NSToolbar,
                                     extents: [NSToolbarItem.Identifier: ClosedRange<CGFloat>]) -> Bool {
        let bar = toolbar.items
        assert(bar.indices.contains(slot) && bar[slot].itemIdentifier == Self.listSeparatorIdentifier)
        let spaces: Set<NSToolbarItem.Identifier> = [.space, .flexibleSpace, .sidebarTrackingSeparator, Self.listSeparatorIdentifier]
        let sectionStart = bar[..<slot].lastIndex { $0.itemIdentifier == .sidebarTrackingSeparator }.map { $0 + 1 } ?? 0
        let navigationalVisible = bar.allSatisfy { item in
            !item.isNavigational || !item.isShownInBar || spaces.contains(item.itemIdentifier) || extents[item.itemIdentifier] != nil
        }
        let listSectionVisible = bar[sectionStart ..< slot].allSatisfy { item in
            !item.isShownInBar || spaces.contains(item.itemIdentifier) || extents[item.itemIdentifier] != nil
        }
        return navigationalVisible && listSectionVisible
    }

    /// Where AppKit put the separator at `slot`, read from the shown items it lays out against
    /// it: a clipped item takes no room, and a navigational one leads the bar. The item after
    /// the separator begins where the separator ends, past any shown spaces between them, which
    /// AppKit keeps at their least while the items after them push the separator back. The item
    /// before it ends where it begins, past any shown spaces between them, once it pushes it past
    /// the divider; short of that, it can stand apart, as it does with the title hidden or a
    /// centred tab group. So a separator pushed by neither side is on its divider, unless it was
    /// dropped from `visibleItems`, or no item is before it and the items after it leave it room:
    /// then the title may push it, and no frame shows where.
    private func readListSeparator(at slot: Int, in toolbar: NSToolbar, divider: CGFloat,
                                   extents: [NSToolbarItem.Identifier: ClosedRange<CGFloat>]) -> ListSeparator.Reading {
        let bar = toolbar.items, half = ListSeparator.width / 2, tolerance = ListSeparator.tolerance
        assert(bar[slot].itemIdentifier == Self.listSeparatorIdentifier)
        let shown = Set((toolbar.visibleItems ?? bar).map(ObjectIdentifier.init))
        let spaces: Set<NSToolbarItem.Identifier> = [.space, .flexibleSpace]
        var before: CGFloat?, beforeGap: CGFloat = 0, beforeClipped = false
        for item in bar[..<slot].reversed() where !item.isNavigational && item.isShownInBar {
            if item.itemIdentifier == .sidebarTrackingSeparator { break }
            if spaces.contains(item.itemIdentifier) {
                if shown.contains(ObjectIdentifier(item)) { beforeGap += ListSeparator.spaceWidth }
                continue
            }
            if let extent = extents[item.itemIdentifier] {
                before = extent.upperBound + beforeGap + half
                break
            }
            beforeClipped = true
        }
        var after: CGFloat?, gap: CGFloat = 0, afterClipped = false
        for item in bar[(slot + 1)...] where !item.isNavigational && item.isShownInBar {
            if spaces.contains(item.itemIdentifier) {
                if shown.contains(ObjectIdentifier(item)) { gap += ListSeparator.spaceWidth }
                continue
            }
            if let extent = extents[item.itemIdentifier] {
                after = extent.lowerBound - gap - half
                break
            }
            afterClipped = true
        }
        let separatorShown = shown.contains(ObjectIdentifier(bar[slot]))
        if let after, gap == 0 {
            if after > divider + tolerance { return .past(lead: after) }
            if after < divider - tolerance { return .short(lead: after) }
            if separatorShown { return .on }
        }
        if let before, before > divider + tolerance { return .past(lead: before) }
        if let after, after < divider - tolerance { return .short(lead: after) }
        // Every item after the separator is clipped: only the overflow button remains there.
        if after == nil && afterClipped { return .crowded }
        // Every item before the separator is clipped while the detail does not crowd it.
        if before == nil && beforeClipped { return .past(lead: divider) }
        // A separator dropped from `visibleItems` (for example under an expanded search field) never stands on its divider.
        if !separatorShown { return after.map(ListSeparator.Reading.short(lead:)) ?? .crowded }
        // Against the items after it, through spaces at their least, the separator stands no further along than the divider.
        if before != nil || after.map({ $0 <= divider + tolerance }) == true { return .on }
        return .unread(after: after)
    }

    /// Each shown item's extent along the bar, in points from its leading edge; nil while
    /// the bar's accessibility children are not its items.
    func itemExtents(in window: NSWindow) -> [NSToolbarItem.Identifier: ClosedRange<CGFloat>]? {
        guard let elements = accessibilityElements else { return nil }
        let rtl = window.windowTitlebarLayoutDirection == .rightToLeft, width = window.frame.width
        var extents: [NSToolbarItem.Identifier: ClosedRange<CGFloat>] = [:]
        for (item, element) in elements {
            // A clipped item's element leaves the window, though `visibleItems` can still name it (macOS 27).
            if let view = element as? NSView, view.window !== window { continue }
            guard let element = element as? NSAccessibilityProtocol else { continue }
            let frame = window.convertFromScreen(element.accessibilityFrame())
            guard frame.width > 0 else { continue }
            extents[item.itemIdentifier] = rtl ? width - frame.maxX ... width - frame.minX : frame.minX ... frame.maxX
        }
        return extents
    }

    /// The list's divider's middle and its column's leading edge, in points from the bar's leading edge.
    private func listDivider(in window: NSWindow) -> (lead: CGFloat, columnLead: CGFloat)? {
        guard let divider = presenter.navigation.stackSplit.listDivider, divider.view.window === window else { return nil }
        let views = divider.view.arrangedSubviews
        guard views.indices.contains(divider.index + 1) else { return nil }
        let list = views[divider.index].convert(views[divider.index].bounds, to: nil)
        let detail = views[divider.index + 1].convert(views[divider.index + 1].bounds, to: nil)
        guard list.width > 0, detail.width > 0 else { return nil }
        let rtl = window.windowTitlebarLayoutDirection == .rightToLeft, width = window.frame.width
        let lead = { (x: CGFloat) in rtl ? width - x : x }
        let middle = list.maxX <= detail.minX ? (list.maxX + detail.minX) / 2 : (detail.maxX + list.minX) / 2
        return (lead(middle), min(lead(list.minX), lead(list.maxX)))
    }
}

extension NSToolbarItem {
    /// Not hidden by its app or Exact (macOS 15): AppKit lays a hidden item out nowhere.
    var isShownInBar: Bool {
        if #available(macOS 15, *) { return !isHidden }
        return true
    }
}

/// Tells the bar when an item the app added (`ExactToolbar.add`) may have changed its
/// width, or moved to or from the navigation area. AppKit lays it out against the list's
/// separator as Exact's own items, whose present already asks for a fit.
final class AppItemWatch {
    private var observations: [NSKeyValueObservation] = []
    private var frame: NSObjectProtocol?
    private var searchWatch: SearchFieldWatch?
    private var parts: [AppItemWatch] = []

    /// How many search interactions ended on this item or its group parts.
    var searchesEnded: Int { (searchWatch?.ended ?? 0) + parts.reduce(0) { $0 + $1.searchesEnded } }

    /// `resized` is told of what `ListSeparator.Face` reads; `moved`, nil for a group's part, of `isNavigational`.
    init(_ item: NSToolbarItem, resized: @escaping () -> Void, moved: (() -> Void)?) {
        watch(item.view, resized)
        observations = [
            item.observe(\.title) { _, _ in resized() },
            item.observe(\.label) { _, _ in resized() },
            item.observe(\.possibleLabels) { _, _ in resized() },
            item.observe(\.image) { _, _ in resized() },
            item.observe(\.isBordered) { _, _ in resized() },
            item.observe(\.visibilityPriority) { _, _ in resized() },
            item.observe(\.view) { [weak self] item, _ in
                self?.watch(item.view, resized)
                resized()
            },
        ]
        if let moved { observations.append(item.observe(\.isNavigational) { _, _ in moved() }) }
        if #available(macOS 15, *) { observations.append(item.observe(\.isHidden) { _, _ in resized() }) }
        if let menu = item as? NSMenuToolbarItem { observations.append(menu.observe(\.showsIndicator) { _, _ in resized() }) }
        if let search = item as? NSSearchToolbarItem {
            let searchWatch = SearchFieldWatch(resized: resized)
            searchWatch.watch(search.searchField) { [weak search] in search?.searchField }
            self.searchWatch = searchWatch
            observations += [
                search.observe(\.searchField) { [weak searchWatch] search, _ in
                    searchWatch?.watch(search.searchField) { [weak search] in search?.searchField }
                    resized()
                },
                search.observe(\.preferredWidthForSearchField) { _, _ in resized() },
            ]
        }
        if let group = item as? NSToolbarItemGroup {
            parts = group.subitems.map { AppItemWatch($0, resized: resized, moved: nil) }
            observations += [
                group.observe(\.subitems) { [weak self] group, _ in
                    self?.parts = group.subitems.map { AppItemWatch($0, resized: resized, moved: nil) }
                    resized()
                },
                group.observe(\.controlRepresentation) { _, _ in resized() },
            ]
        }
    }

    private func watch(_ view: NSView?, _ changed: @escaping () -> Void) {
        if let frame { NotificationCenter.default.removeObserver(frame) }
        frame = view.map { NotificationCenter.default.addObserver(forName: NSView.frameDidChangeNotification, object: $0, queue: nil) { _ in changed() } }
    }

    deinit {
        if let frame { NotificationCenter.default.removeObserver(frame) }
    }
}
#endif
