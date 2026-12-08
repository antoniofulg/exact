#if os(iOS) || os(tvOS)
import GameController
import UIKit
import ExactKit

/// Whether a canvas asks for iPadOS pointer lock (`data-pointer-lock="true"`,
/// after a press on it): an app's view controller answers `prefersPointerLocked`
/// with this, as ExactIOS's does.

final class CanvasInputHost {
    weak var view: NodeView?
    private var inactive: NSObjectProtocol?
    private var touches: [ObjectIdentifier: Int] = [:]
    private var samples: [ObjectIdentifier: (sequence: CanvasTouchSamples, buttons: Int)] = [:]
    private var keys: [String: String] = [:]
    private var nextTouch = 1
    private let multiple: Bool

    init(view: NodeView) {
        self.view = view
        #if os(tvOS)
        // tvOS has no multitouch.
        multiple = false
        #else
        multiple = view.isMultipleTouchEnabled
        view.isMultipleTouchEnabled = true
        #endif
        inactive = NotificationCenter.default.addObserver(forName: UIApplication.willResignActiveNotification, object: nil, queue: .main) { [weak self] _ in self?.blur() }
        focusIfUnheld()
        DispatchQueue.main.async { [weak self] in self?.focusIfUnheld() }
    }
    /// Whether this canvas hears the pads: once its world reads them.
    private(set) var padsOpened = false
    var blurPending = false
    func openPads() {
        guard !padsOpened else { return }
        padsOpened = true
        CanvasPads.open().add(self)
    }
    /// Pads go to the canvas holding the focus, as keys do.
    var padFocus: Bool { hasCanvasFocus }
    var hasCanvasFocus: Bool {
        guard let view else { return false }
        return view.canvasFocusOwner()?.inputCanvas === view
    }
    private var hasEditableChildFocus: Bool {
        guard let view, view.window != nil, let responder = NodeView.firstResponder(in: view) else { return false }
        if let focused = NodeView.innermost(responder), focused.isFormEditor {
            return focused.inputCanvas === view
        }
        return (responder is UITextField || responder is UITextView) && NodeView.innermost(responder)?.inputCanvas === view
    }
    var shouldBlur: Bool {
        guard let view else { return false }
        #if os(iOS)
        if view.presenter?.keyboardPrompt?.isFirstResponder == true { return true }
        #endif
        if view.window == nil || hasEditableChildFocus { return true }
        return !hasCanvasFocus && !hasPointerControls
    }
    private func focusIfUnheld() {
        guard let v = view, let window = v.window, !CanvasInputHost.hasFocus(window) else { return }
        _ = v.focusCanvas()
    }
    deinit {
        unlock()
        if let inactive { NotificationCenter.default.removeObserver(inactive) }
        #if !os(tvOS)
        view?.isMultipleTouchEnabled = multiple
        #endif
    }
    /// iPadOS pointer lock for a canvas marked `data-pointer-lock="true"`: the
    /// app's controller answers `prefersPointerLocked` from this, and while the
    /// scene is locked a connected mouse's raw motion and its three buttons
    /// (GameController's `GCMouse`) reach the canvas as the web's locked pointer.
    /// One canvas owns the request at a time.
    nonisolated(unsafe) static private(set) weak var lockOwner: CanvasInputHost?
    private var locking = false, mouseButtons = 0
    private var lockable: Bool {
        guard let data = view?.props["dataset"]?.data(using: .utf8),
              let words = try? JSONSerialization.jsonObject(with: data) as? [String: String] else { return false }
        return words["pointer-lock"] == "true"
    }
    #if os(tvOS)
    // tvOS has no pointer lock.
    private var sceneLocked: Bool { false }
    #else
    private var sceneLocked: Bool { view?.window?.windowScene?.pointerLockState?.isLocked == true }
    #endif
    private func lock() {
        guard !locking, lockable, let input = GCMouse.current?.mouseInput else { return }
        CanvasInputHost.lockOwner?.unlock()
        locking = true; CanvasInputHost.lockOwner = self
        #if !os(tvOS)
        view?.window?.rootViewController?.setNeedsUpdateOfPrefersPointerLocked()
        #endif
        input.mouseMovedHandler = { [weak self] _, dx, dy in self?.locked(dx: CGFloat(dx), dy: CGFloat(-dy), bit: 0, down: false) }
        for (bit, button) in [(1, input.leftButton), (2, input.rightButton), (4, input.middleButton)] {
            button?.pressedChangedHandler = { [weak self] _, _, down in self?.locked(dx: 0, dy: 0, bit: bit, down: down) }
        }
    }
    func unlock() {
        guard locking else { return }
        locking = false; mouseButtons = 0
        if CanvasInputHost.lockOwner === self { CanvasInputHost.lockOwner = nil }
        if let input = GCMouse.current?.mouseInput {
            input.mouseMovedHandler = nil
            for button in [input.leftButton, input.rightButton, input.middleButton] { button?.pressedChangedHandler = nil }
        }
        #if !os(tvOS)
        view?.window?.rootViewController?.setNeedsUpdateOfPrefersPointerLocked()
        #endif
    }
    /// The press that asked for the lock went out as a touch whose up the
    /// locked scene never delivers: end every live touch before GCMouse speaks.
    private func cancelTouches() {
        guard let view else { return }
        for (token, id) in touches.sorted(by: { $0.value < $1.value }) {
            guard var sequence = samples[token]?.sequence else { continue }
            sequence.cancel { phase, sample, _ in
                let p = view.local(sample.point)
                view.canvases?.input(view, ["t": "pointer", "phase": phase, "id": id,
                    "x": p.x, "y": p.y, "dx": 0, "dy": 0, "kind": "mouse", "buttons": 0],
                    timestamp: sample.timestamp)
            }
        }
        touches.removeAll()
        samples.removeAll()
    }
    private func locked(dx: CGFloat, dy: CGFloat, bit: Int, down: Bool) {
        guard let view, sceneLocked else { return }
        cancelTouches()
        let before = mouseButtons
        if down { mouseButtons |= bit } else { mouseButtons &= ~bit }
        let phase = bit == 0 || (before != 0 && mouseButtons != 0) ? "move" : down ? "down" : "up"
        let p = CGPoint(x: view.bounds.midX, y: view.bounds.midY)
        view.canvases?.input(view, ["t": "pointer", "phase": phase, "id": 1, "x": p.x, "y": p.y, "dx": dx, "dy": dy, "kind": "mouse", "buttons": mouseButtons])
    }
    private static func hasFocus(_ view: UIView) -> Bool { NodeView.firstResponder(in: view) != nil }
    func releaseKeyboard() {
        guard let view else { return }
        unlock()
        let held = keys.sorted { $0.key < $1.key }
        keys.removeAll()
        (view.canvases as? CanvasesHost)?.releaseKeyboard(of: view, keys: held)
    }
    func blur() {
        blurPending = false
        unlock()
        touches.removeAll(); samples.removeAll(); keys.removeAll()
        if let view { (view.canvases as? CanvasesHost)?.blurSurface(of: view) }
        CanvasPads.opened?.blurred(self)
    }
    func touches(_ values: Set<UITouch>, phase: String, source: NodeView, event: UIEvent? = nil) -> Bool {
        guard let view, phase != "down" || (!view.disabled && !view.inert) else { return false }
        if phase == "down" {
            reconcileBlurIfPending()
            guard self.view === view, view.canvasInput === self, !view.disabled, !view.inert else { return false }
        }
        var sent = false
        for touch in values where touch.view === source || source.isSurfaceControl {
            let token = ObjectIdentifier(touch)
            if phase == "down" {
                guard self.view === view, view.canvasInput === self, !view.disabled, !view.inert else { return sent }
                let id = nextTouch
                nextTouch += 1
                if source.isSurfaceControl || source.ownsSurfaceControl {
                    let p = source.local(touch.location(in: nil))
                    let ok = source.control(phase, id: id, point: p, timestamp: touch.timestamp)
                    if ok, self.view === view, view.canvasInput === self,
                       (view.canvases as? CanvasesHost)?.entries[view.id]?.controls[id] != nil {
                        touches[token] = id
                    }
                    sent = ok || sent; continue
                }
                guard source === view else { continue }
                _ = view.focusSurfacePointer()
                guard self.view === view, view.canvasInput === self, !view.disabled, !view.inert else { return sent }
                touches[token] = id
            }
            guard let id = touches[token] else { continue }
            let p = source.local(touch.location(in: nil))
            if source.isSurfaceControl || source.ownsSurfaceControl {
                let ok = source.control(phase, id: id, point: p, timestamp: touch.timestamp)
                if phase == "up" || phase == "cancel" {
                    touches.removeValue(forKey: token); samples.removeValue(forKey: token)
                }
                sent = ok || sent; continue
            }
            guard source === view else {
                if phase == "up" || phase == "cancel" {
                    touches.removeValue(forKey: token); samples.removeValue(forKey: token)
                }
                continue
            }
            if phase == "down" { lock() }
            if sceneLocked { cancelTouches(); continue } // the locked mouse speaks through GCMouse
            // An iPad's mouse or trackpad (an indirect pointer) reports its buttons.
            #if os(tvOS)
            // tvOS has no mouse buttons.
            let mouse = false, buttons = phase == "up" || phase == "cancel" ? 0 : 1
            #else
            let mouse = touch.type == .indirectPointer, mask = event?.buttonMask ?? []
            let buttons = phase == "up" || phase == "cancel" ? 0 : !mouse ? 1
                : (mask.contains(.primary) ? 1 : 0) | (mask.contains(.secondary) ? 2 : 0) | (mask.contains(.button(3)) ? 4 : 0)
            #endif
            let current = CanvasTouchSamples.Sample(point: touch.location(in: nil), timestamp: touch.timestamp)
            let coalesced = (event?.coalescedTouches(for: touch) ?? []).map {
                CanvasTouchSamples.Sample(point: $0.location(in: nil), timestamp: $0.timestamp)
            }
            var sequence = samples[token]?.sequence ?? CanvasTouchSamples()
            let previousButtons = samples[token]?.buttons ?? buttons
            // The hardware keyboard's modifiers, as the web's `shiftKey`, `ctrlKey`, `altKey` and `metaKey` (Command).
            let flags = event?.modifierFlags ?? []
            sequence.forward(phase: phase, current: current, coalesced: coalesced) { part, sample, delta in
                let held = part == "move" && (phase == "up" || phase == "cancel") ? previousButtons : buttons
                let p = source.local(sample.point)
                let from = source.local(CGPoint(x: sample.point.x - delta.x, y: sample.point.y - delta.y))
                view.canvases?.input(view, ["t": "pointer", "phase": part, "id": id,
                    "x": p.x, "y": p.y, "dx": p.x - from.x, "dy": p.y - from.y,
                    "kind": mouse ? "mouse" : "touch", "buttons": held,
                    "shiftKey": flags.contains(.shift), "ctrlKey": flags.contains(.control),
                    "altKey": flags.contains(.alternate), "metaKey": flags.contains(.command)], timestamp: sample.timestamp)
            }
            samples[token] = (sequence, buttons)
            if phase == "up" || phase == "cancel" {
                touches.removeValue(forKey: token); samples.removeValue(forKey: token)
            }
            sent = true
        }
        return sent
    }
    func presses(_ presses: Set<UIPress>, down: Bool, source: NodeView) -> Bool {
        guard let view else { return false }
        var handled = false
        for press in presses {
            guard let key = press.key else { continue }
            let code = KeyCodes.hid(key.keyCode.rawValue)
            if down && code == "Escape" { unlock() } // the web's way out of a lock
            // A control already holding the key's contact takes a second down
            // and sends nothing (`pressedControlKey`), so `keys` stays the
            // canvas's own: its release is sent below.
            if (source.isSurfaceControl || !down) && ["Space", "Enter", "NumpadEnter"].contains(code) {
                if source.controlKey(code, down: down, timestamp: press.timestamp) { handled = true; continue }
            }
            if down {
                guard source.isFirstResponder, source.forwardsCanvasKey(code,
                    command: !key.modifierFlags.intersection([.command, .control]).isEmpty) else { continue }
            } else if keys[code] == nil { continue }
            let repeated = down && keys[code] != nil
            let name = key.characters.isEmpty ? KeyCodes.key(code) : key.characters
            if down { keys[code] = name } else { keys.removeValue(forKey: code) }
            view.canvases?.input(view, ["t": "key", "code": code, "key": name, "down": down, "repeat": repeated], timestamp: press.timestamp)
            handled = true
        }
        return handled && !presses.contains { $0.key?.modifierFlags.contains(.command) == true }
    }
    /// Only the hit canvas yields the presenter's recognizers. The window's
    /// four-finger dev recognizers retain their own delegate and cancel normally.
}


#endif

