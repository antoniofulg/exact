// Native controls on AppKit: a native button (LLP 1069.011), and what every
// control kind shares: the registry, faces and measuring. The other kinds
// (LLP 1069.001: switches, checkboxes, radios, ranges, selects, dates,
// progress) are `ControlLink`'s, reached through `family`.
#if os(macOS)
import AppKit

private final class CapturedFont {
    let font: NSFont?
    init(_ font: NSFont?) { self.font = font }
}
private let pristineControlSizes = NSMapTable<NSControl, NSNumber>.weakToStrongObjects()
private let pristineControlFonts = NSMapTable<NSControl, CapturedFont>.weakToStrongObjects()

extension NSControl.ControlSize {
    /// Maps Contract `-exact-control-size` names to AppKit control sizes.
    package static func exact(_ name: String?) -> NSControl.ControlSize? {
        switch name {
        case "mini": .mini
        case "small": .small
        case "medium": .regular
        case "large": .large
        default: nil
        }
    }
    /// Maps wire codes (`0` mini, `1` small, `2` medium, `3` large) to AppKit control sizes.
    package static func exact(code: UInt8) -> NSControl.ControlSize {
        switch code {
        case 0: .mini
        case 1: .small
        case 3: .large
        default: .regular
        }
    }
    /// Inspection name for AppKit's `controlSize`.
    package var exactName: String {
        if #available(macOS 26.0, *), self == .extraLarge { return "extraLarge" }
        return switch self {
        case .mini: "mini"
        case .small: "small"
        case .large: "large"
        default: "regular"
        }
    }
}

extension NSControl {
    /// The node whose box holds this control.
    package var ownerNode: NodeView? { sequence(first: self as NSView, next: \.superview).lazy.compactMap { $0 as? NodeView }.first }
    package var ariaUnavailableFromNode: Bool { ownerNode?.ariaUnavailable ?? false }

    /// Applies an authored `-exact-control-size`, recording the control's
    /// pristine size on first override and restoring it when cleared (`nil`).
    /// Returns whether `controlSize` changed.
    @discardableResult
    package func applyExactControlSize(_ name: String?) -> Bool {
        let before = controlSize
        if let next = NSControl.ControlSize.exact(name) {
            if pristineControlSizes.object(forKey: self) == nil {
                pristineControlSizes.setObject(NSNumber(value: before.rawValue), forKey: self)
            }
            if before != next { controlSize = next }
        } else if let pristine = pristineControlSizes.object(forKey: self) {
            pristineControlSizes.removeObject(forKey: self)
            if let restored = NSControl.ControlSize(rawValue: pristine.uintValue), before != restored {
                controlSize = restored
            }
        }
        return controlSize != before
    }

    /// Sets `font` to `target` when non-nil, capturing the control's pristine
    /// `NSFont?` (including `nil`) on first override, and restores that captured
    /// font when `target` is `nil`. Returns whether `font` changed.
    private func applyCapturedFont(_ target: NSFont?) -> Bool {
        let before = font
        if let target {
            if pristineControlFonts.object(forKey: self) == nil {
                pristineControlFonts.setObject(CapturedFont(before), forKey: self)
            }
            if font != target { font = target }
        } else if let pristine = pristineControlFonts.object(forKey: self) {
            pristineControlFonts.removeObject(forKey: self)
            if font != pristine.font { font = pristine.font }
        }
        return font != before
    }

    /// Updates a control's font for `-exact-control-size` alone (used by lent
    /// toolbar and alert fields whose authored typography is AppKit's),
    /// capturing the pristine `NSFont?` on first override and restoring it on
    /// clear. Returns whether `font` changed.
    @discardableResult
    package func applyExactControlSizeFont(_ authoredSize: String?) -> Bool {
        let target = NSControl.ControlSize.exact(authoredSize) != nil
            ? NSFont.systemFont(ofSize: NSFont.systemFontSize(for: controlSize))
            : nil
        return applyCapturedFont(target)
    }

    /// Updates a control's font for `-exact-control-size` and authored
    /// typography (`font-size`, `font-weight`, `font-family`, `font-style`),
    /// capturing the pristine `NSFont?` on first override and restoring it when
    /// neither is authored. Returns whether `font` changed.
    @discardableResult
    package func applyExactControlFont(owner: NodeView, authoredSize: String?) -> Bool {
        let sizeFont = NSFont.systemFont(ofSize: NSFont.systemFontSize(for: controlSize))
        let hasSize = owner.wrote("font_size") && owner.style["font_size"]?.number != nil
        let hasWeight = owner.wrote("font_weight") && owner.style["font_weight"]?.number != nil
        let hasFamily = owner.wrote("font_family") && owner.style["font_family"]?.number != nil
        let hasSlant = owner.wrote("font_style") && owner.style["font_style"]?.string != nil
        let authoredFont: NSFont?
        if hasSize || hasWeight || hasFamily || hasSlant {
            if let fromEngine = owner.authoredTitleFont(over: sizeFont) {
                authoredFont = fromEngine
            } else {
                let points = hasSize ? owner.number("font_size", sizeFont.pointSize) : sizeFont.pointSize
                let weight = hasWeight ? min(1000, Int(owner.number("font_weight", 400))) : TextEngine.controlWeight(sizeFont)
                var fallback = TextEngine.cssWeight(weight, size: points) {
                    NSFont.systemFont(ofSize: points, weight: TextEngine.namedWeight($0))
                }
                if hasSlant, owner.style["font_style"]?.string == "italic" {
                    fallback = NSFontManager.shared.convert(fallback, toHaveTrait: .italicFontMask)
                }
                authoredFont = fallback
            }
        } else {
            authoredFont = nil
        }
        let target = authoredFont ?? (NSControl.ControlSize.exact(authoredSize) != nil ? sizeFont : nil)
        return applyCapturedFont(target)
    }
}

package final class ControlHost: NSObject {
    package unowned let presenter: Presenter
    package var controls: [UInt32: NSControl] = [:]
    /// Which control each node shows (`ControlKinds`), to remake it when that changes.
    package var kinds: [UInt32: String] = [:]
    private struct ReportedControlSize: Equatable {
        let size: CGSize
        let kind: String
        let controlSize: NSControl.ControlSize
        let fontSize: Double?
    }
    /// The size, kind, controlSize and computed fontSize last reported per control,
    /// so each is published once while kernel mark-key changes with equal geometry
    /// still re-report.
    private var reported: [UInt32: ReportedControlSize] = [:]
    /// Sizes measured and not yet reported (`reportMeasured`).
    private var measured: [(UInt32, CGSize?)] = []
    /// A select's menu as last built, so a batch that leaves it alone does not rebuild it.
    package var menus: [UInt32: SelectMenu] = [:]
    /// A range's last reported value while it moves, so each is sent once.
    package var lastRange: [UInt32: String] = [:]
    /// Each native button's face, select's options and radio's group as the
    /// last batch applied gave it. The runtime computes them from a control's
    /// props and viewless contents: a batch that changes one carries it as the
    /// runtime made it (`Batch.controlReads`), so what shows is the batches
    /// applied so far, never a batch that has not applied (LLP 1072 §3.5). A
    /// batch the runtime did not make drops the faces it may change, and a
    /// read with none taken asks the runner.
    private var faces: [UInt32: ButtonFace] = [:]
    private var selectMenus: [UInt32: SelectMenu] = [:], radioGroups: [UInt32: RadioGroup] = [:]
    func took(_ reads: [UInt32: ControlRead]) {
        for (id, read) in reads {
            if let face = read.face { faces[id] = ButtonFace(json: face) }
            if let select = read.select { selectMenus[id] = SelectMenu(json: select) }
            if let radio = read.radio { radioGroups[id] = RadioGroup(json: radio) }
        }
    }
    package func selectMenu(_ id: UInt32) -> SelectMenu { selectMenus[id] ?? presenter.selectOptions?(id) ?? SelectMenu() }
    func group(_ id: UInt32) -> RadioGroup? { radioGroups[id] ?? radioGroup?(id) }
    func face(_ id: UInt32) -> ButtonFace {
        if let face = faces[id] { return face }
        let face = presenter.buttonFace?(id) ?? ButtonFace()
        faces[id] = face
        return face
    }
    /// Asks for the face of `id` again at its next read.
    func faceChanged(_ id: UInt32) { faces.removeValue(forKey: id) }
    /// Asks for every face again at its next read.
    func facesChanged() { faces.removeAll() }
    /// A range's bound value last written into it: written again only when
    /// it changes (LLP 1069.001 D4, amended 2026-10-04).
    package var appliedRange: [UInt32: String] = [:]
    /// Value controls whose `value` a batch wrote and that have not shown it (`valueWritten`).
    package var writtenValues: Set<UInt32> = []
    /// The author's `disabled` last written into each control other than a native button; a new control has none
    /// and is enabled. It is written again only when it changes, so a hatch's `isEnabled` holds through a batch
    /// that leaves `disabled` alone.
    private var appliedDisabled: [UInt32: String] = [:]
    /// The value control whose own event is being sent, and whether a batch
    /// wrote its `value` meanwhile (`deliver`).
    package var delivering: (id: UInt32, wrote: Bool)?
    /// A radio's group from the kernel (`exact_radio_group`; x2apps survey #2).
    var radioGroup: ((UInt32) -> RadioGroup)?
    /// A painted group's keys from the kernel (`exact_role_keys`; LLP 1166.000 D2).
    var roleKeys: ((_ view: UInt32, _ key: String?, _ focused: UInt32?) -> RoleKeys?)?
    /// Each `progress`'s spinner (ProgressMac.swift): a view, not a
    /// control, so beside `controls`; and those turning, which AppKit does
    /// not say.
    package var spinners: [UInt32: NSProgressIndicator] = [:]
    package var animating: Set<UInt32> = []
    /// Each determinate `progress`'s bar (LLP 1116 D8), beside them.
    package var bars: [UInt32: NSProgressIndicator] = [:]

    init(_ presenter: Presenter) { self.presenter = presenter }

    /// The kinds other than a native button.
    lazy var family: any ControlKinding = ControlLink.make?(self) ?? NoControlKinds()

    package func isOn(_ control: NSControl) -> Bool {
        ((control as? NSSwitch)?.state ?? (control as? NSButton)?.state) == .on
    }

    package func setOn(_ control: NSControl, _ on: Bool) {
        let state: NSControl.StateValue = on ? .on : .off
        if let s = control as? NSSwitch, s.state != state { s.state = state }
        if let b = control as? NSButton, b.state != state { b.state = state }
    }

    /// The control the node shows, made (or remade, when its kind changes).
    private func control(for node: NodeView) -> NSControl {
        let kind = ControlKinds.kind(node.props)
        if let existing = controls[node.id], kinds[node.id] == kind { return existing }
        controls.removeValue(forKey: node.id)?.removeFromSuperview()
        menus.removeValue(forKey: node.id)
        appliedRange.removeValue(forKey: node.id)
        writtenValues.remove(node.id)
        appliedDisabled.removeValue(forKey: node.id)
        let made: NSControl
        if kind == "button" { // LLP 1069.011
            made = makeNativeButton(node)
            made.target = self
            made.action = #selector(nativePressed(_:))
        } else {
            made = family.make(kind, for: node)
        }
        made.tag = Int(node.id)
        controls[node.id] = made
        kinds[node.id] = kind
        return made
    }

    /// Refresh the colour separately from the value. An appearance change can arrive while AppKit tracks a control.
    package func applyColors(_ control: NSControl, _ owner: NodeView) {
        let accent = owner.cgColor("accent_color").flatMap(NSColor.init(cgColor:))
        if let button = control as? NativeButtonMac {
            configureNative(button, owner, accent: accent)
        } else {
            family.applyAccent(accent, to: control)
        }
    }

    package func sync() {
        let owners = ControlKinds.indexed.flatMap { presenter.carrying($0) }.filter { $0.kind == "control" }
        let live = Set(owners.map(\.id))
        // A leaving control keeps drawing until its exit ends (LLP 1069.011 D9).
        let leaving = Set(presenter.leaving.values.flatMap { $0.members.map(\.id) })
        for id in Array(controls.keys) where !live.contains(id) && !leaving.contains(id) {
            controls.removeValue(forKey: id)?.removeFromSuperview()
            reported.removeValue(forKey: id)
            if presenter.views[id] == nil { faces[id] = nil; selectMenus[id] = nil; radioGroups[id] = nil }
            kinds.removeValue(forKey: id)
            menus.removeValue(forKey: id)
            lastRange.removeValue(forKey: id)
            appliedRange.removeValue(forKey: id)
            writtenValues.remove(id)
            appliedDisabled.removeValue(forKey: id)
        }
        var sizes: [(UInt32, CGSize?)] = []
        for owner in owners {
            let control = control(for: owner)
            if owner.style["appearance"]?.string == "none" {
                // The author's box is the look; the node keeps its role.
                control.removeFromSuperview()
                continue
            }
            let mount = owner.controlMount
            if control.superview !== mount { mount.addSubview(control) }
            control.isHidden = owner.cssVisibilityHidden
            // `outline: none` (LLP 1104 D6): AppKit draws the control no ring.
            let ring: NSFocusRingType = owner.outlineNone ? .none : .default
            if control.focusRingType != ring { control.focusRingType = ring; control.noteFocusRingMaskChanged() }
            applyColors(control, owner)
            if !(control is NativeButtonMac) {
                family.configure(control, owner, checked: owner.props["checked"].map { $0 == "true" })
                let disabled = owner.props["disabled"]
                if appliedDisabled[owner.id] != disabled {
                    appliedDisabled[owner.id] = disabled
                    control.isEnabled = !owner.disabled
                }
                control.setAccessibilityLabel(owner.authoredLabel)
                control.setAccessibilityIdentifier(owner.props["testId"])
            }
            // A native button is sized by its node's box and has answered its fitting size already (D11):
            // its intrinsic size, an AppKit measure on every batch, is read only for the other controls.
            let natural = control is NativeButtonMac ? .zero : family.naturalSize(control, owner)
            let box = control is NativeButtonMac ? owner.bounds : owner.contentBox()
            // A slider's track spans its box, as the web's does; a native
            // button fills it, its chrome inside (LLP 1069.011 D6); the
            // others keep their own size, centred.
            if control is NativeButtonMac {
                // The box is the button's alignment rect, as its natural size
                // is; its bezel's shadow and insets fall outside it.
                let frame = control.frame(forAlignmentRect: box)
                if control.frame != frame { control.frame = frame }
                if let button = control as? NativeButtonMac, let face = button.written?.face {
                    ButtonConfigurationMac.corners(face, to: button, size: box.size)
                }
            } else {
                let width = control is NSSlider ? box.width : natural.width
                control.frame = CGRect(x: box.midX - width / 2, y: box.midY - natural.height / 2,
                                       width: width, height: natural.height)
            }
            // Buttons already received their fitting answer before publication (D11).
            if !(control is NativeButtonMac) {
                let report = ReportedControlSize(
                    size: natural,
                    kind: kinds[owner.id] ?? "",
                    controlSize: NSControl.ControlSize.exact(owner.style["control_size"]?.string) ?? .regular,
                    fontSize: owner.style["font_size"]?.number
                )
                if reported[owner.id] != report {
                    reported[owner.id] = report
                    sizes.append((owner.id, natural))
                }
            }
        }
        if !sizes.isEmpty {
            measured += sizes
            DispatchQueue.main.async { [weak self] in self?.presenter.session?.reportMeasured() }
        }
        family.syncProgress()
    }

    func appearanceChanged(_ owner: NodeView) {
        if let control = controls[owner.id] ?? presenter.segments.control(of: owner.id) {
            applyColors(control, owner)
        }
    }

    /// Sizes measured and not yet reported.
    var owesSizes: Bool { !measured.isEmpty }

    /// Lays out with the sizes measured since the last report, when the session
    /// says (`ExactSession.reportMeasured`): once the batch being applied is,
    /// before its frame shows, so a box under a layout transition never shows
    /// where the default size put it (#134); else, for a sync outside a batch,
    /// on the next turn or once the owner's earlier batches land. A control
    /// destroyed before then reports nothing. A layout can size a control
    /// again: a few rounds, as it settles.
    func reportMeasured() {
        for _ in 0..<3 where !measured.isEmpty {
            var latest: [UInt32: CGSize?] = [:]
            for (id, size) in measured where controls[id] != nil && presenter.views[id] != nil { latest[id] = size }
            measured = []
            if !latest.isEmpty { presenter.onIntrinsic?(latest.map { ($0.key, $0.value) }) }
        }
    }

    #if EXACT_AGENT
    /// The agent's `tap` (LLP 1069.001 D9): the control's own activation.
    package func activate(_ node: NodeView) -> Bool? {
        // A native button takes the ordinary click path (LLP 1069.011 D10).
        guard let control = controls[node.id], !(control is NativeButtonMac) else { return nil }
        guard control.window != nil, control.isEnabled, !node.inert, !control.isHiddenOrHasHiddenAncestor else { return false }
        return family.activate(control, node)
    }

    func observation(_ node: NodeView) -> [String: Any]? {
        if let progress = family.progressObservation(node) { return progress }
        guard let control = controls[node.id] else { return nil }
        if let b = control as? NativeButtonMac { return nativeObservation(b) }
        return family.observation(control)
    }
    #endif

    func reset() {
        for control in controls.values { control.removeFromSuperview() }
        controls.removeAll()
        for spinner in spinners.values { spinner.stopAnimation(nil); spinner.removeFromSuperview() }
        spinners.removeAll()
        for bar in bars.values { bar.removeFromSuperview() }
        bars.removeAll()
        animating.removeAll()
        reported.removeAll()
        measured.removeAll()
        kinds.removeAll()
        menus.removeAll()
        lastRange.removeAll()
        appliedRange.removeAll()
        writtenValues.removeAll()
        appliedDisabled.removeAll()
        faces.removeAll()
        selectMenus.removeAll()
        radioGroups.removeAll()
    }
}

#endif
