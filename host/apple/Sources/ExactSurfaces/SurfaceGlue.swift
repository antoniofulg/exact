// What the core's surface glue asks of this session's surfaces (LLP 1047.001
// D4; `ExactKit/SurfaceInput.swift`): its controls and the agent's world.
import Foundation
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import ExactKit

extension CanvasesHost {
    /// Whether a surface control's contact is `node`'s.
    func ownsControl(_ node: UInt32) -> Bool {
        entries.values.contains { $0.controls.values.contains { $0.node == node } }
    }

    /// Whether a pointer-owned (non-keyboard, non-assistive) surface control is held on `canvas`.
    func hasPointerControls(on canvas: UInt32) -> Bool {
        entries[canvas]?.controls.keys.contains { $0 < NodeView.firstReservedContact } == true
    }

    /// Whether `e` is still the active live surface entry for its view.
    func isCurrent(_ e: Entry) -> Bool {
        entries[e.view.id] === e && e.id != 0
    }

    /// Cancel controls and deliver blur directly even if the canvas has already left its window.
    func blurSurface(of view: NodeView) {
        guard let e = entries[view.id], e.view === view else { return }
        // Re-entry during cancelControls loses nothing: controls are already cleared and this pass sends the single blur on unwind.
        guard !e.blurring else { return }
        e.blurring = true
        defer { e.blurring = false }
        cancelControls(e)
        if isCurrent(e), e.wantsInput, let m = e.module {
            _ = input(e, m, ["t": "blur"])
        }
    }

    /// Release held keyboard keys, modifiers and keyboard-owned control contacts
    /// on `view`'s current surface when focus leaves while a pointer control stays held.
    func releaseKeyboard(of view: NodeView, keys: [(String, String)], modifiers: [String] = []) {
        guard let e = entries[view.id], e.view === view, e.id != 0, e.wantsInput, let m = e.module else { return }
        for (code, key) in keys {
            guard isCurrent(e) else { return }
            _ = input(e, m, ["t": "key", "code": code, "key": key, "down": false, "repeat": false])
        }
        for code in modifiers {
            guard isCurrent(e) else { return }
            _ = input(e, m, ["t": "key", "code": code, "key": KeyCodes.key(code), "down": false, "repeat": false])
        }
        let contacts = e.controls.keys.filter { $0 >= NodeView.firstReservedContact }.sorted()
        for contact in contacts {
            guard isCurrent(e) else { return }
            guard let owner = e.controls.removeValue(forKey: contact) else { continue }
            _ = input(e, m, ["t": "control", "name": owner.name, "phase": "cancel", "id": contact, "x": owner.position.x, "y": owner.position.y])
        }
    }

    /// Synchronously settle pending canvas blurs once another node takes focus,
    /// and blur any enclosing canvas when one of its own editors takes focus.
    func reconcileFocus(focused node: NodeView?) {
        if let node, node.isFormEditor, let canvas = node.inputCanvas,
           let input = canvas.canvasInput as? CanvasInputHost {
            input.blur()
        }
        for e in Array(entries.values) {
            (e.view.canvasInput as? CanvasInputHost)?.reconcileBlurIfPending()
        }
    }

    /// Cancel every contact `node` holds on a surface.
    func cancelControls(of node: UInt32) {
        for e in Array(entries.values) {
            guard let m = e.module else { continue }
            let contacts = e.controls.filter { $0.value.node == node }.map(\.key).sorted()
            for contact in contacts {
                guard isCurrent(e) else { break }
                guard let owner = e.controls.removeValue(forKey: contact) else { continue }
                _ = input(e, m, ["t":"control", "name":owner.name, "phase":"cancel", "id":contact, "x":owner.position.x, "y":owner.position.y])
            }
        }
    }

    /// A surface control's phase from `node` (LLP 1046.002 §3).
    func control(_ node: NodeView, _ phase: String, id contact: Int, point: CGPoint, timestamp: Double?) -> Bool {
        guard !modules.isEmpty else { return false }
        let entry: Entry?
        if phase == "down" {
            guard node.props["action"] != nil, !node.disabled, !node.inert, let canvas = node.inputCanvas, let initial = live(canvas.id) else { return false }
            if initial.controls[contact] != nil { return true }
            (canvas.canvasInput as? CanvasInputHost)?.reconcileBlurIfPending()
            guard node.props["action"] != nil, !node.disabled, !node.inert,
                  node.presenter?.views[node.id] === node,
                  node.inputCanvas === canvas,
                  live(canvas.id) === initial else { return false }
            if contact != NodeView.assistiveContact { _ = node.focusSurfacePointer() }
            guard let name = node.props["action"], !node.disabled, !node.inert,
                  node.presenter?.views[node.id] === node,
                  node.inputCanvas === canvas,
                  let e = live(canvas.id), e === initial else { return false }
            if e.controls[contact] != nil { return true }
            e.controls[contact] = SurfaceControl(node:node.id, name:name, offset:node.convert(.zero, to:canvas), position:point)
            entry = e
        } else {
            // Prefer this node's captured owner, then the addressed canvas. A
            // cross-view release may use a unique contact, never dictionary order.
            let owners = entries.values.filter { $0.controls[contact] != nil }
            entry = owners.first { $0.controls[contact]?.node == node.id }
                ?? node.inputCanvas.flatMap { canvas in owners.first { $0.view === canvas } }
                ?? (owners.count == 1 ? owners[0] : nil)
        }
        guard let e = entry else { return false }
        if ["up", "cancel"].contains(phase), contact < NodeView.firstReservedContact {
            (e.view.canvasInput as? CanvasInputHost)?.reconcileBlurIfPending()
        }
        guard isCurrent(e), let m = e.module, var owner = e.controls[contact] else { return false }
        let p = node.convert(point, to:e.view)
        owner.position = CGPoint(x:p.x-owner.offset.x, y:p.y-owner.offset.y)
        if ["up", "cancel"].contains(phase) { e.controls.removeValue(forKey:contact) }
        else { e.controls[contact] = owner }
        let ok = input(e, m, ["t":"control", "name":owner.name, "phase":phase, "id":contact, "x":owner.position.x, "y":owner.position.y], timestamp:timestamp)
        if phase == "down", !ok, isCurrent(e), e.controls[contact]?.node == node.id {
            e.controls.removeValue(forKey: contact)
        }
        return ok
    }

    #if EXACT_AGENT
    /// The agent's `world` op on a surface (LLP 1046.001).
    func world(_ agent: Agent, _ request: [String: Any]) -> [String: Any] {
        let id = request["id"] as? UInt32
        let missing: [String: Any] = ["error": "view \(request["id"] ?? "undefined") has no world"]
        guard let id, let e = live(id) else { return missing }
        let op = request["op"] as? String ?? ""
        if op == "screenshot", request["form"] as? String == "save" { return save(e) }
        // A look frame (LLP 1127.000): the module draws it offscreen and its pixels come back in the reply.
        if op == "screenshot", request["form"] as? String == "look" { return self.agent(id, request) ?? missing }
        if op == "focus" {
            guard e.wantsInput else { return ["error": "view \(id)'s surface does not take input"] }
            return ["ok": e.view.focusCanvas()]
        }
        // The agent's pad (LLP 1127.003 D3): the world queues it as a host's pad event.
        if (op == "type" && (request["key"] as? String)?.hasPrefix("Gamepad") == true) || (op == "tap" && request["stick"] != nil) {
            guard e.wantsInput else { return ["error": "view \(id)'s surface does not take input"] }
            return self.agent(id, request) ?? missing
        }
        guard ["layout", "state", "tree"].contains(op) else { return ["error": "world does not answer \(op)"] }
        var request = request
        let rect = agent.box(e.view)
        // A `layout` with a point and no entity is the pick (LLP 1046.001 D2): a form, not a ninth name.
        if op == "layout", request["entity"] == nil {
            if let x = request["x"] as? Double { request["x"] = x - rect.minX }
            if let y = request["y"] as? Double { request["y"] = y - rect.minY }
        }
        var reply = self.agent(id, request) ?? missing
        for key in ["entity", "hit"] {
            if var entity = reply[key] as? [String: Any], var screen = entity["screen"] as? [String: Any] {
                if let x = screen["x"] as? Double { screen["x"] = x + rect.minX }
                if let y = screen["y"] as? Double { screen["y"] = y + rect.minY }
                entity["screen"] = screen
                reply[key] = entity
            }
        }
        return reply
    }

    /// The agent's `type` on a surface's view.
    func type(_ agent: Agent, _ view: NodeView, _ request: [String: Any]) -> [String: Any] {
        guard let e = live(view.id), e.view === view else { return ["error": "view \(view.id) has no world"] }
        guard e.wantsInput else { return ["error": "view \(view.id)'s surface does not take input"] }
        guard let key = request["key"] as? String, let device = KeyCodes.device(key) else { return ["error": "canvas key needs a device code"] }
        let phase = request["phase"] as? String
        guard phase == nil || phase == "down" || phase == "up" else { return ["error": "key: not a phase: \(phase!)"] }
        guard view.focusCanvas() else { return ["error": "view \(view.id) could not take focus"] }
        if phase == "down", let token = request["releaseKey"] as? String, let module = e.module {
            let surface = e.id
            agent.keyReleases[token] = { [weak self, weak e] in
                let reply: [String: Any] = ["typed": view.id, "key": key, "phase": "up", "delivery": "recognized"]
                // Destruction removes the held device state too. Never send to a replacement.
                guard let self, let e, self.entries[view.id] === e, e.id == surface else { return reply }
                guard self.input(e, module, ["t": "key", "code": device.code, "key": device.key, "down": false, "repeat": false]) else {
                    return ["error": "view \(view.id)'s surface refused key release"]
                }
                return reply
            }
        }
        for step in phase.map({ [$0] }) ?? ["down", "up"] {
            guard input(view, ["t": "key", "code": device.code, "key": device.key, "down": step == "down", "repeat": false]) else {
                return ["error": "view \(view.id)'s surface refused input"]
            }
        }
        var reply: [String: Any] = ["typed": view.id, "key": key, "delivery": "recognized"]
        if let phase { reply["phase"] = phase }
        return reply
    }
    #endif
}

extension CanvasInputHost {
    func focused() {
        blurPending = false
        CanvasPads.opened?.resync()
    }
    /// Reconcile pads and blur once responders settle: UIKit and AppKit resign
    /// the old responder before its successor takes over, so moving focus between
    /// a canvas and its own controls keeps active touches, keys and controls.
    func focusLeft() {
        CanvasPads.opened?.reconcile()
        guard !blurPending else { return }
        blurPending = true
        DispatchQueue.main.async { [weak self] in self?.reconcileBlurIfPending() }
    }
    func reconcileBlurIfPending() {
        guard blurPending else { return }
        blurPending = false
        guard view?.canvasInput === self else { return }
        if shouldBlur { blur() }
        else if !hasCanvasFocus { releaseKeyboard() }
    }
    var hasPointerControls: Bool {
        guard let view, let host = view.canvases as? CanvasesHost else { return false }
        return host.hasPointerControls(on: view.id)
    }
}
