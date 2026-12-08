// Single-line UIKit text field for Contract `input`, split from TextAreaIOS.swift
// to keep every source file under the repository's 1,500-line cap.
#if os(iOS) || os(tvOS)
import UIKit

final class TextField: UITextField {
    /// Where the surface draws it, inside a placed canvas child (PlacedAccessibilityIOS.swift).
    override var accessibilityFrame: CGRect {
        get { placedAccessibilityFrame ?? super.accessibilityFrame }
        set { super.accessibilityFrame = newValue }
    }
    override var accessibilityActivationPoint: CGPoint {
        get { placedActivationPoint(from: super.accessibilityActivationPoint) ?? super.accessibilityActivationPoint }
        set { super.accessibilityActivationPoint = newValue }
    }
    weak var owner: NodeView?
    #if os(iOS)
    override var accessibilityDropPointDescriptors: [UIAccessibilityLocationDescriptor]? {
        get { owner.flatMap { $0.presenter?.dragIn?.dropPoints(of: $0) } ?? super.accessibilityDropPointDescriptors }
        set { super.accessibilityDropPointDescriptors = newValue }
    }
    #endif
    // A commit that changes no text sends no editing change: a `direction`
    // that came while it was marked applies here (LLP 1001 §1).
    override func unmarkText() {
        super.unmarkText()
        owner?.applyFieldDirection()
    }
    override func resignFirstResponder() -> Bool {
        let wasFirst = isFirstResponder
        let resigned = super.resignFirstResponder()
        if resigned, wasFirst {
            // Keep any live touch hold registered across focus changes;
            // it ends on touch/gesture completion, cancellation, or detach.
            ResignTrace.resigned(self, node: owner?.id)
        }
        return resigned
    }
    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil {
            pressHold?.cancel()
            #if os(iOS)
            owner?.presenter?.editorDetached(self)
            #endif
            ResignTrace.detached(self, node: owner?.id)
        }
    }
    private var pressHold: TouchPressHold?
    deinit { pressHold?.cancel() }
    func earlyPressBegan(_ touch: UITouch) {
        let hold = pressHold ?? TouchPressHold(fields: owner?.presenter?.fieldSelections, scope: self)
        pressHold = hold
        hold.earlyBegan(touch, fields: owner?.presenter?.fieldSelections, scope: self)
    }
    func earlyPressEnded(_ touch: UITouch) {
        pressHold?.earlyEnded(touch)
    }
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        let hold = pressHold ?? TouchPressHold(fields: owner?.presenter?.fieldSelections, scope: self)
        pressHold = hold
        hold.viewBegan(touches, fields: owner?.presenter?.fieldSelections, scope: self)
        super.touchesBegan(touches, with: event)
    }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesEnded(touches, with: event)
        pressHold?.viewEnded(touches, event: event)
    }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        super.touchesCancelled(touches, with: event)
        pressHold?.viewEnded(touches, event: event)
    }
    /// The hardware key whose handlers ran in `pressesBegan`: UIKit's own
    /// Backspace or Return for it does not run them again.
    var heard: String?
    override func textRect(forBounds bounds: CGRect) -> CGRect { owner?.nativeEditorRect(in: bounds) ?? super.textRect(forBounds: bounds) }
    override func editingRect(forBounds bounds: CGRect) -> CGRect { owner?.nativeEditorRect(in: bounds) ?? super.editingRect(forBounds: bounds) }
    override func placeholderRect(forBounds bounds: CGRect) -> CGRect { owner?.nativeEditorRect(in: bounds) ?? super.placeholderRect(forBounds: bounds) }
    #if !os(tvOS)
    /// A search field's clear button sits where `UISearchTextField`'s does.
    override func clearButtonRect(forBounds bounds: CGRect) -> CGRect { owner?.searchChrome?.clearButtonRect(forBounds: bounds) ?? super.clearButtonRect(forBounds: bounds) }
    #endif
    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let remaining=owner?.pressedControls(presses,down:true) ?? presses
        if remaining.isEmpty { return }
        if owner?.editorKeyDown(remaining) == true { return }
        heard = remaining.first?.key.map(NodeView.keyName)
        super.pressesBegan(remaining,with:event)
    }
    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        heard = nil
        let remaining=owner?.pressedControls(presses,down:false) ?? presses
        if !remaining.isEmpty {owner?.editorKeyUp(remaining); super.pressesEnded(remaining,with:event)}
    }
    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        heard = nil
        let remaining=owner?.pressedControls(presses,down:false) ?? presses
        if !remaining.isEmpty {super.pressesCancelled(remaining,with:event)}
    }
    override var textInputMode: UITextInputMode? {
        if owner?.props["emojiPicker"] == "true",
           let emoji = UITextInputMode.activeInputModes.first(where: { $0.primaryLanguage == "emoji" }) {
            return emoji
        }
        return super.textInputMode
    }
    /// UIKit puts the caret at the end as a field takes the focus, which is
    /// no selection of the person's; one a script set while it had no focus
    /// is shown instead (x2apps codeedit #2).
    override func becomeFirstResponder() -> Bool {
        if owner?.keepsFocus(from: self) == true { return false } // a prevented pointerdown's touch (LLP 1005 §3)
        #if !os(tvOS)
        owner?.presenter?.session?.view?.installKeyboardProbe()
        #endif
        let selections = owner?.presenter?.fieldSelections
        let ok = selections?.quietly { super.becomeFirstResponder() } ?? super.becomeFirstResponder()
        if ok, let owner { selections?.focused(owner) }
        return ok
    }
    override func setMarkedText(_ markedText: String?, selectedRange: NSRange) {
        owner?.presenter?.supersedePress() // composed text, as typed text
        owner?.presenter?.heldKey(at: owner) // a key on a held node lets its hold go (HeldState.swift)
        if let selections = owner?.presenter?.fieldSelections {
            selections.nativeEdit(owner, replacement: markedText ?? "", marked: true) { super.setMarkedText(markedText, selectedRange: selectedRange) }
        } else { super.setMarkedText(markedText, selectedRange: selectedRange) }
    }
    override func insertText(_ text: String) {
        owner?.presenter?.supersedePress() // typed text, as a key (PressHandoffIOS)
        owner?.presenter?.heldKey(at: owner) // a key on a held node lets its hold go (HeldState.swift)
        if let selections = owner?.presenter?.fieldSelections {
            selections.nativeEdit(owner, replacement: text, marked: markedTextRange != nil) { super.insertText(text) }
        } else { super.insertText(text) }
    }
    override func deleteBackward() {
        owner?.presenter?.supersedePress()
        owner?.presenter?.heldKey(at: owner) // a key on a held node lets its hold go (HeldState.swift)
        if heard != "Backspace", let owner, !owner.disabled, owner.presenter?.keyDown(at: owner, "Backspace") == true { return }
        if let selections = owner?.presenter?.fieldSelections {
            selections.nativeEdit(owner, replacement: "", marked: markedTextRange != nil) { super.deleteBackward() }
        } else { super.deleteBackward() }
    }
    // DOM's clipboard events, before the field's own (Clipboard.swift).
    override func copy(_ sender: Any?) { NodeView.fieldEdit(owner, #selector(NodeView.copy(_:))) { super.copy(sender) } }
    override func cut(_ sender: Any?) { NodeView.fieldEdit(owner, #selector(NodeView.cut(_:))) { super.cut(sender) } }
    #if os(iOS)
    /// The pasteboard `canPerformAction` and `paste` inspect; nil uses `UIPasteboard.general`.
    var pasteboard: UIPasteboard?
    private var forwardingPaste = false
    override func paste(_ sender: Any?) { performPaste(#selector(paste(_:)), sender: sender) }
    override func pasteAndMatchStyle(_ sender: Any?) { performPaste(#selector(pasteAndMatchStyle(_:)), sender: sender) }
    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if let owner, owner.fieldIsEditable {
            if owner.pastesFiles(action, on: pasteboard) { return true }
        } else if isEnabled, owner?.pastesDeclaredAttachment(action, on: pasteboard) == true {
            return false
        }
        return super.canPerformAction(action, withSender: sender)
    }
    private func performPaste(_ action: Selector, sender: Any?) {
        // Drop re-entry from an embedder target that redirects the forwarded attachment back to this field.
        guard !forwardingPaste else { return }
        if let owner, !owner.fieldIsEditable, owner.clipboardHearer(#selector(NodeView.paste(_:))) != nil {
            let board = pasteboard ?? .general
            // `canPerformAction` cannot separate `UIPasteboard.urls = [file]` from a web link
            // without reading values. Decide at the paste itself, forwarding any attachment up
            // the responder chain as declining `canPerformAction` would have.
            let claim = NodeView.pasteClaim(board)
            if !claim.urls.isEmpty || claim.png != nil {
                if let target = next?.target(forAction: action, withSender: sender), (target as AnyObject) !== self {
                    forwardingPaste = true
                    defer { forwardingPaste = false }
                    UIApplication.shared.sendAction(action, to: target, from: sender, for: nil)
                }
                return
            }
            NodeView.fieldEdit(owner, #selector(NodeView.paste(_:)), board: board, files: []) {
                if super.canPerformAction(#selector(paste(_:)), withSender: sender) { super.paste(sender) }
            }
            return
        }
        NodeView.fieldEdit(owner, #selector(NodeView.paste(_:)), board: pasteboard) {
            if super.canPerformAction(#selector(paste(_:)), withSender: sender) { super.paste(sender) }
        }
    }
    #else
    override func paste(_ sender: Any?) {
        NodeView.fieldEdit(owner, #selector(NodeView.paste(_:))) {
            if super.canPerformAction(#selector(paste(_:)), withSender: sender) { super.paste(sender) }
        }
    }
    #endif
}
#endif
