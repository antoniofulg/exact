// @ref LLP 1115.002 D7.6 — a full-screen route covers the window's content.
// Where the window's content is the sidebar's controller
// (`ExactSidebarController`), the page's view is one of its panes, and a
// route presented `fullscreen` would be laid out and drawn in that pane: the
// list's column, or the page beside a sidebar. So the selected stack's routes
// from its first full-screen route up, less those in a sheet or a popover,
// are shown in one view over the split view, each laid out in a block that
// view's size (`BlockHost`, D8.2): the box the page has alone in a window,
// which is the viewport `exactViewport()` and `vw` read. A window with no
// such controller needs none of this: the page is its content.
//
// While the cover shows a route, what is outside it in its window is inert,
// as what is outside an open dialog is (`Presenter.coverBlocks`), AppKit's
// own parts of the split view with it (`ExactSidebarController.setCovered`).
// A route that leaves with an exit stays in the cover until the exit ends,
// over the window it reveals, which is live again.
#if os(macOS)
import AppKit
import ExactKit

extension NodeView {
    /// A full-screen route whose author wrote its background (`transparent` included): it is drawn over what it
    /// covers, which stays shown under it (Charlie, 2026-11-10). One that wrote none stands on the page's ground.
    var paintsOverPage: Bool {
        props["navigationPresentation"] == "fullscreen" && (wrote("background_color") || wrote("background_image"))
    }
}

/// What holds a window's focus, with a field's selection, read before the view moves or becomes inert, to
/// give it the focus again.
struct RouteFocus {
    weak var owner: NSView?
    weak var window: NSWindow?
    private let selection: NSRange?

    init(window: NSWindow?, owner: NSView?) {
        self.window = window
        self.owner = owner
        let editor = (owner as? NSTextField)?.currentEditor() as? NSTextView ?? owner as? NSTextView
        selection = editor?.selectedRange()
    }

    func restore() {
        guard let window, let owner, owner.window === window, window.makeFirstResponder(owner),
              let range = selection, let editor = window.firstResponder as? NSTextView else { return }
        let length = editor.string.utf16.count
        let start = min(range.location, length)
        editor.setSelectedRange(NSRange(location: start, length: min(range.length, length - start)))
    }
}

final class RouteCover {
    private unowned let presenter: Presenter
    private weak var controller: ExactSidebarController?
    /// The routes in the cover's view: the wanted ones, and one that plays its exit there.
    private var held: [UInt32: NodeView] = [:]
    /// The routes the last batch gave the cover, bottom to top (`NavigationHost.project`).
    private var wanted: [NodeView] = []
    private var queued = false

    init(_ presenter: Presenter) { self.presenter = presenter }

    /// The view the routes are laid out in, while it holds one.
    var pane: BlockView? { held.isEmpty ? nil : controller?.routeCover?.pane }
    /// That view while the cover shows a live route (`Presenter.coverBlocks`).
    var blockingPane: BlockView? { controller?.contentCovered == true ? pane : nil }
    func holds(_ route: NodeView) -> Bool { held[route.id] === route }
    /// Whether the cover's ground shows under `view`; nil for a view outside the cover (`standsOnSplitGround`).
    func ground(under view: NSView) -> Bool? {
        guard !held.isEmpty, let cover = controller?.routeCover, view.isDescendant(of: cover.pane) else { return nil }
        return !cover.ground.isHidden
    }

    /// Each batch, the routes the cover holds from now on. With none wanted and none held nothing is queued.
    func project(_ routes: [NodeView]) {
        wanted = routes
        guard !routes.isEmpty || !held.isEmpty else { return }
        schedule()
    }

    private func schedule() {
        guard !queued else { return }
        queued = true
        presenter.afterBatch { [weak self] in
            guard let self else { return }
            self.queued = false
            self.present()
        }
    }

    /// The controller whose panes the cover goes over; nil where the page is the window's content.
    var targetController: ExactSidebarController? {
        // The cover is a subview of the controller's view over its split view. AppKit does not promise the two
        // are different views (`NSSplitViewController.h`, `splitView`: "It is not guaranteed to be the same
        // view as the receivers 'view' property"), and a subview added to a split view is a pane. Where they
        // are one view the route stays in the page's view.
        let split = presenter.navigationHost.split
        guard !split.painted, let controller = split.controller, controller.holds(presenter),
              controller.view !== controller.splitView else { return nil }
        return controller
    }

    /// The size of the cover's box, known before its view is made: an arriving route's entrance is asked at it
    /// (`RouteTransitions.changed`).
    var targetSize: CGSize? {
        guard let controller = targetController else { return nil }
        let view = controller.view
        return (controller.exactView.underlapsChrome ? view.bounds : view.safeAreaRect).size
    }

    /// After the batch, where a controller holds the session's view: the routes move in and out, each laid out
    /// at the cover's size, and the cover shows while it holds one.
    private func present() {
        guard let controller = targetController else {
            detach()
            return
        }
        let navigation = presenter.navigationHost
        let split = navigation.split
        if self.controller !== controller { detach(); self.controller = controller }
        let live = wanted.filter { presenter.views[$0.id] === $0 && !presenter.dialogs.owns($0) }
        let ids = Set(live.map(\.id))
        let wasCovered = controller.contentCovered
        let wasShown = controller.routeCover?.isHidden == false
        var moved = false
        defer {
            if moved || wasShown != (controller.routeCover?.isHidden == false) { presenter.menus.layout() }
            if wasCovered != controller.contentCovered || (moved && controller.contentCovered) { refreshInputGates() }
        }
        for (id, route) in held where !ids.contains(id) || presenter.views[id] !== route {
            // A route playing its exit stays until the exit ends (`retire`).
            if route.superview === controller.routeCover?.pane, presenter.isLeaving(route) { continue }
            moved = true
            release(route)
        }
        guard !live.isEmpty || !held.isEmpty else {
            controller.setCovered(false)
            controller.routeCover?.isHidden = true
            return
        }
        let cover = controller.installRouteCover()
        cover.isHidden = false
        // The lowest route the cover shows: the window is inert under it, and the page's ground stands under it
        // unless it paints over the page or is still arriving. A route that is only leaving has neither.
        let shown = live.first { !$0.isHidden }
        let groundHidden = shown.map { $0.paintsOverPage || $0.id == navigation.transitions.held?.arriving } ?? true
        let groundChanged = cover.ground.isHidden != groundHidden
        cover.ground.isHidden = groundHidden
        let pane = cover.pane
        if pane.sizeChanged == nil {
            pane.sizeChanged = { [weak self] _ in self?.resize() }
            pane.positionChanged = { [weak self] in self?.resize() }
            pane.pointerTracking = { [weak presenter] event in
                if event.window?.isKeyWindow == true || event.type == .mouseExited { presenter?.trackPointer(event) }
            }
        }
        let moving = live.filter { !holds($0) || $0.superview !== pane }
        let focus: RouteFocus?
        if !moving.isEmpty, let window = pane.window, let owner = presenter.dialogs.focusOwner(window),
           moving.contains(where: { owner.isDescendant(of: $0) }) {
            focus = RouteFocus(window: window, owner: owner)
        } else { focus = nil }
        for route in moving {
            moved = true
            split.yieldToCover(route)
            held[route.id] = route
            presenter.blocks.show(route, in: pane, block: .size(pane.bounds.size), placement: split.placement(of: route, in: pane))
            if !groundChanged { route.sheetGroundChanged() }
            presenter.keyViewLoopStale = true
        }
        // Bottom to top as their stack is: a route shows through the one over it.
        if moved { presenter.orderChildren(live, in: pane) }
        // A view that moves resigns the focus: an arriving route's `autofocus` field takes it again. Then what
        // is still under the cover gives the keyboard up.
        focus?.restore()
        controller.setCovered(shown != nil)
        if groundChanged {
            for route in held.values where route.superview === pane { route.sheetGroundChanged() }
        }
    }

    /// The cover's view has another size or place: each route's block follows.
    func resize() {
        guard let pane else { return }
        let split = presenter.navigationHost.split
        for route in held.values where route.superview === pane {
            presenter.blocks.resize(route, .size(pane.bounds.size), placement: split.placement(of: route, in: pane))
        }
    }

    /// Back to its authored parent, unless a sheet has taken it from the cover since.
    private func release(_ route: NodeView) {
        held[route.id] = nil
        guard let pane = controller?.routeCover?.pane, route.superview === pane else { return }
        presenter.blocks.release(route)
        route.sheetGroundChanged()
        presenter.keyViewLoopStale = true
    }

    /// A leaving route's exit ended (`Presenter.endExit`).
    func retire(_ route: NodeView) {
        release(route)
        schedule()
    }

    /// No controller holds the session's view any more: the page is the window's content again.
    func detach() {
        for route in Array(held.values) { release(route) }
        hide()
        controller = nil
    }

    /// A restart: every view goes.
    func reset() {
        if let pane {
            for route in held.values where route.superview === pane { route.removeFromSuperview() }
        }
        wanted = []
        held.removeAll()
        queued = false
        hide()
    }

    private func hide() {
        controller?.routeCover?.isHidden = true
        if let controller, controller.contentCovered {
            controller.setCovered(false)
            refreshInputGates()
        }
    }

    /// The cover began or stopped blocking, or its routes changed under it: every node's gate is read again.
    private func refreshInputGates() {
        presenter.keyViewLoopStale = true
        presenter.dialogs.refreshInputGates()
        presenter.shortcuts.sync()
    }

    func groundChanged() { controller?.routeCover?.ground.sync() }
}

/// The cover over the split view: the page's ground, and over it the pane its routes are laid out in.
final class RouteCoverView: NSView {
    let ground: SplitGround
    let pane = BlockView(frame: .zero)
    /// Whether it takes the pointer from the window under it: while it shows a live route, and not while one
    /// only plays its exit.
    var blocksInput = false

    init(presenter: Presenter) {
        ground = SplitGround(presenter: presenter, opaque: true)
        super.init(frame: .zero)
        for child in [ground as NSView, pane] {
            child.autoresizingMask = [.width, .height]
            addSubview(child)
        }
    }
    required init?(coder: NSCoder) { nil }

    override func hitTest(_ point: NSPoint) -> NSView? { blocksInput ? super.hitTest(point) : nil }
}
#endif
