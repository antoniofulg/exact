// @ref LLP 1104 D3–D6: AppKit chrome around the kernel's editor content rect.
#if os(macOS)
import AppKit
import CoreText

extension NodeView {
    /// AppKit's bezel cannot be recoloured. A themed input paints its
    /// ground through Exact's box and keeps the kernel's editor geometry.
    var fieldGround: CGColor? {
        guard field != nil, pageField == nil, isNativeTextControl, !fieldInCell,
              let color = ThemeRoles.color("Field", in: self) else { return nil }
        var ground: CGColor?
        effectiveAppearance.performAsCurrentDrawingAppearance { ground = color.cgColor }
        return ground
    }
    func fieldOutline() -> CGPath? { nil }
    var isNativeTextControl: Bool {
        (field != nil || textArea != nil) && props["markup"] != "markdown" && style["appearance"]?.string != "none"
    }
    /// The rect a native field's cell sets its text in: the content box's
    /// line, out by the field editor's line fragment padding, which the
    /// kernel's chrome holds (`FieldChromeCache.measure`), so the glyphs
    /// start at the content box's edge. A grouped row's field is out by it
    /// already (`layoutField`).
    func nativeEditorRect(in proposed: NSRect) -> NSRect? {
        guard pageField == nil, isNativeTextControl, let rect = kernelContentBox else { return nil }
        // Layout's insets less what the drawn box lost to the pixel grid, so
        // the text keeps layout's width (`PixelGridMac.swift`).
        let content = proposed.insetBy(left: rect.minX, top: rect.minY,
            right: max(0, layoutBounds.width - rect.maxX) + bounds.width - layoutBounds.width,
            bottom: max(0, layoutBounds.height - rect.maxY) + bounds.height - layoutBounds.height)
        let line = field?.font.map { cssLine(in: content, font: $0) } ?? content
        return fieldInCell ? line : line.insetBy(dx: -Self.editorPadding, dy: 0)
    }
    /// An input the author draws (`appearance: none`) has the kernel's
    /// content box for its frame; its line is placed as a native one's, and
    /// AppKit's horizontal placement is kept.
    func authoredEditorRect(_ appKit: NSRect, in proposed: NSRect) -> NSRect? {
        guard pageField == nil, !isNativeTextControl, let font = field?.font else { return nil }
        let line = cssLine(in: proposed, font: font)
        return NSRect(x: appKit.minX, y: line.minY, width: appKit.width, height: line.height)
    }
    /// Where NSTextFieldCell must draw a single-line input's text for its
    /// glyphs to stand where CSS puts them. CSS centres the line box in the
    /// content box (Chrome's inner editor) and puts the baseline half the
    /// leading below the line box's top; the cell draws its line at the
    /// rect's top, the baseline the font's ascent, rounded to a point,
    /// below it (the field is flipped). The line box rounds in the window's
    /// device pixels, as a textarea's and a paragraph's do (LLP 1008 §3), so
    /// at 2x the baseline, and the rect's top, can be on a half point.
    func cssLine(in box: NSRect, font: NSFont) -> NSRect {
        let (above, below) = CSSLineBox.extents(font as CTFont, height: usedLineHeight, scale: pixelScale ?? 1)
        let baseline = box.minY + (box.height - above - below) / 2 + above
        let top = max(box.minY, baseline - CSSLineBox.content(font as CTFont).0)
        return NSRect(x: box.minX, y: top, width: box.width, height: max(0, min(box.maxY, baseline + below) - top))
    }
    static let editorPadding = NSTextView.fieldEditor().textContainer?.lineFragmentPadding ?? 0
    func layoutField() {
        // A field the window's toolbar hosts is AppKit's to place and to style (LLP 1115.002 D2).
        guard let field, pageField == nil else { return }
        // AppKit sets a borderless field's text in from its frame by the field
        // editor's line fragment padding (2 points, which the cell's drawing
        // rect leaves out). Out by that on each side, a grouped row's field
        // has its text at the node's edges, where a row's title does, and an
        // author-drawn one at its content box's, where CSS puts it.
        let out = fieldInCell || !isNativeTextControl ? Self.editorPadding : 0
        field.frame = (isNativeTextControl ? bounds : contentBox()).insetBy(dx: -out, dy: 0)
        layoutStepper() // a number input's stepper takes the field's trailing end (LLP 1116.007 D4)
        field.needsDisplay = true
    }
    /// The AppKit class an input's field is: a password's secure field; a
    /// native search input's `NSSearchField` (LLP 1115 D8: its magnifier, its
    /// clear button, Escape clearing it); a plain field otherwise, including
    /// a search input the author draws (`appearance: none`).
    var wantedFieldClass: FieldClass {
        if props["type"] == "password" { return .secure }
        if props["type"] == "search", props["markup"] != "markdown", style["appearance"]?.string != "none" { return .search }
        return .plain
    }
    /// A different class on AppKit, so a changed `type` or appearance remakes
    /// the field in place, keeping its editing and selection.
    func remakeFieldIfNeeded() {
        guard let f = field else { return }
        // A field lent to an alert is remade there, in its accessory view
        // (`AlertHost.relend`); the toolbar's header takes back a field that
        // is no longer a search field's (HeaderMac.swift).
        if pageField != nil {
            if FieldClass(f) != wantedFieldClass.lentToAlert { presenter?.alerts.relend(self) }
            return
        }
        let wanted = wantedFieldClass
        guard FieldClass(f) != wanted else { return }
        let n = makeField(wanted)
        n.frame = f.frame
        n.stringValue = f.stringValue
        n.font = f.font
        n.textColor = f.textColor
        // A style can remake it (`appearance`), and a style's pass assigns
        // no props.
        applyPlaceholder(n)
        applyFieldProps(n)
        replaceField(f, with: n) {
            f.removeFromSuperview()
            (clipBox ?? self).addSubview(n)
        }
    }
    /// What the field's props say of it besides its value and placeholder.
    func applyFieldProps(_ f: NSTextField) {
        f.contentType = Autofill.contentType(props["autocomplete"], fallback: nil) // LLP 1102 §3.6
        f.isEnabled = !disabled
        f.isEditable = !disabled && props["editable"] != "false"
    }
    /// `n` in `f`'s place, which `install` puts it in, keeping the editing
    /// and its selection.
    func replaceField(_ f: NSTextField, with n: NSTextField, install: () -> Void) {
        let selection = editingEditor.map { presenter?.fieldSelections.current(self) ?? FieldSelection($0.selectedRange()) }
        keepingEditing(f) {
            install()
            field = n
            if let selection, n.window?.makeFirstResponder(n) == true {
                if let selections = presenter?.fieldSelections { selections.restore(self, selection) }
                else { _ = showSelection(selection.range) }
            }
        }
    }
    func styleNativeField() {
        remakeFieldIfNeeded()
        guard let field, pageField == nil else { return }
        let native = isNativeTextControl
        // @ref LLP 1115.002 D6 — a grouped form's field has no bezel, no
        // ground and no ring: the row is the field, as SwiftUI's `Form` has it.
        let themed = fieldGround != nil
        let bezel = native && !fieldInCell && !themed
        let standard = FieldChromeCache.platformField(kind: FieldClass(field).chromeKind)
        field.isBezeled = bezel
        field.bezelStyle = standard.bezelStyle
        field.drawsBackground = bezel && standard.drawsBackground
        field.backgroundColor = bezel ? standard.backgroundColor : .clear
        field.applyExactControlSize(native ? style["control_size"]?.string : nil)
        field.focusRingType = outlineNone || (native && fieldInCell) || themed ? .none : native ? .default : .exterior
        restyleFieldFocus()
        syncFieldSide()
        if native, editingEditor == nil {
            field.attributedStringValue = NSAttributedString(string: field.stringValue, attributes: fieldTextAttributes)
        }
        if let editor = field.currentEditor() as? NSTextView { styleFieldEditor(editor) }
        applyPlaceholder(field)
        field.needsDisplay = true // its cell reads `-webkit-font-smoothing` as it draws
        layoutField()
    }
    /// The field's own alignment and base direction, set once no editor has
    /// it: the control's setters, its cell's too, end an editor's editing,
    /// which a new `direction` (an unsaid `start` changing side) must not.
    /// Its editor takes both meanwhile (`styleFieldEditor`), and the field
    /// at the end of the editing.
    func syncFieldSide() {
        guard let field, field.currentEditor() == nil else { return }
        if field.alignment != fieldAlignment { field.alignment = fieldAlignment }
        if field.baseWritingDirection != fieldBaseDirection { field.baseWritingDirection = fieldBaseDirection }
    }
    /// Applies authored `-exact-control-size` to a field lent to the window's
    /// toolbar or an alert, capturing its pristine size and font on first
    /// override and restoring both when cleared (LLP 1069.011.001 D8).
    func applyLentFieldControlSize() {
        guard pageField != nil, let field else { return }
        let authored = isNativeTextControl ? style["control_size"]?.string : nil
        let sizeChanged = field.applyExactControlSize(authored)
        let fontChanged = field.applyExactControlSizeFont(authored)
        if fontChanged, let editor = field.currentEditor() as? NSTextView, !editor.hasMarkedText(), let font = field.font {
            editor.font = font
        }
        if sizeChanged || fontChanged {
            field.invalidateIntrinsicContentSize()
            if let stack = field.superview as? NSStackView {
                stack.setFrameSize(stack.fittingSize)
            }
            field.needsDisplay = true
        }
    }
    /// A field lent to the toolbar or an alert, which no page chrome styles:
    /// its control size, side and base, its editor's text too (LLP 1001 §1, LLP 1069.011.001 D8).
    func styleLentFieldSide() {
        guard pageField != nil, let field else { return }
        applyLentFieldControlSize()
        syncFieldSide()
        if let editor = field.currentEditor() as? NSTextView, !editor.hasMarkedText() {
            applyBaseDirection(to: editor)
            if editor.alignment != fieldAlignment { editor.alignment = fieldAlignment }
        }
    }
    /// A plain field's paragraph base direction: CSS `direction`, said either
    /// way as Apple text's is (`TextEngine.setBaseDirection`), so no first
    /// strong character picks it (LLP 1001 §1). Where it is unsaid and the
    /// document's text is natural, AppKit's text system resolves each
    /// paragraph itself, as an `NSTextField`'s does (LLP 1060.000 D3).
    var fieldBaseDirection: NSWritingDirection {
        if TextStyle.isNatural(style) { return .natural }
        return style["direction"]?.string == "rtl" ? .rightToLeft : .leftToRight
    }
    var fieldAlignment: NSTextAlignment {
        switch style["text_align"]?.string {
        case "left": return .left
        case "center": return .center
        case "right": return .right
        case "end": return style["direction"]?.string == "rtl" ? .left : .right
        case "start": return style["direction"]?.string == "rtl" ? .right : .left
        case "justify": return .justified
        default: return style["direction"]?.string == "rtl" ? .right : .left // `start`, as the web's
        }
    }
    var fieldTextAttributes: [NSAttributedString.Key: Any] {
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = fieldAlignment
        paragraph.baseWritingDirection = fieldBaseDirection
        return [.font: field?.font ?? NSFont.systemFont(ofSize: NSFont.systemFontSize(for: .regular)),
                .foregroundColor: field?.textColor ?? NSColor.controlTextColor,
                .kern: number("letter_spacing"), .paragraphStyle: paragraph]
    }
    func styleFieldEditor(_ editor: NSTextView) {
        editor.insertionPointColor = caretColor
        editor.drawAntialiased(drawsAntialiased)
        if isNativeTextControl, !editor.hasMarkedText() {
            let attributes = fieldTextAttributes
            editor.textStorage?.addAttributes(attributes, range: NSRange(location: 0, length: editor.string.utf16.count))
            editor.typingAttributes.merge(attributes) { _, next in next }
            editor.alignment = fieldAlignment
        }
        if !editor.hasMarkedText() {
            applyBaseDirection(to: editor)
            if editor.alignment != fieldAlignment { editor.alignment = fieldAlignment } // its cell's, set while it edits
        }
        applyTextChecking(editor)
    }
    func applyFieldContent(_ op: BatchOp) {
        let box = op.contentRect
        applyKernelContentBox(box, padding: op.contentPadding)
        let cell = box != nil && op.fieldCell == true
        if cell != fieldInCell {
            fieldInCell = cell
            styleNativeField()
            styleTextArea()
            layoutField()
        }
    }
}

/// AppKit draws the scroll view's ring while its document editor owns focus.
final class TextAreaScroll: NSScrollView {
    weak var owner: NodeView?
    override var focusRingMaskBounds: NSRect {
        uncovered(owner?.isNativeTextControl == true && window?.firstResponder === documentView ? bounds : .zero)
    }
    override func drawFocusRingMask() {
        if !focusRingMaskBounds.isEmpty { NSBezierPath(rect: bounds).fill() }
    }
    /// With a `resize` grip the vertical scroller ends above the grip's
    /// corner, as Chrome's scrollbar ends above its scroll corner.
    override func tile() {
        super.tile()
        guard let owner, let vertical = verticalScroller, owner.subviews.contains(where: { $0 is ResizeGrip }) else { return }
        let corner = convert(owner.resizeGripFrame, from: owner)
        var frame = vertical.frame
        if isFlipped {
            frame.size.height = max(0, min(frame.maxY, corner.minY) - frame.minY)
        } else {
            let bottom = max(frame.minY, corner.maxY)
            (frame.size.height, frame.origin.y) = (max(0, frame.maxY - bottom), bottom)
        }
        if frame != vertical.frame { vertical.frame = frame }
    }
}
enum FieldClass {
    case plain, secure, search
    init(_ field: NSTextField) { self = field is NSSecureTextField ? .secure : field is NSSearchField ? .search : .plain }
    /// The kernel's `FieldKind` code, which keys `FieldChromeCache`.
    var chromeKind: UInt8 { switch self { case .plain: 0; case .secure: 1; case .search: 2 } }
    /// The class of the field an alert's accessory view holds for an input
    /// of this class: a secure field for a password, a plain one otherwise.
    var lentToAlert: FieldClass { self == .secure ? .secure : .plain }
}

/// A search field's cell, as `FieldCell` (Accessibility.swift): its text in
/// the kernel's content rect (measured from this same class,
/// `FieldChromeCache`), its buttons where AppKit puts them.
final class SearchFieldCell: NSSearchFieldCell {
    /// The input's node is its field's delegate, in the page and in the
    /// window's toolbar alike (LLP 1115.002 D2): there too it edits in the
    /// session's editor, which tells the node of a composition and of a
    /// copy, cut or paste. The rectangles below use the page's content box;
    /// a lent field keeps AppKit's geometry.
    override func fieldEditor(for controlView: NSView) -> NSTextView? {
        ((controlView as? NSTextField)?.delegate as? NodeView)?.presenter?.fieldEditor ?? super.fieldEditor(for: controlView)
    }
    override func drawingRect(forBounds rect: NSRect) -> NSRect {
        fieldNode?.nativeEditorRect(in: rect) ?? super.drawingRect(forBounds: rect)
    }
    override func titleRect(forBounds rect: NSRect) -> NSRect {
        fieldNode?.nativeEditorRect(in: rect) ?? super.titleRect(forBounds: rect)
    }
    override func searchTextRect(forBounds rect: NSRect) -> NSRect {
        fieldNode?.nativeEditorRect(in: rect) ?? super.searchTextRect(forBounds: rect)
    }
    override func drawInterior(withFrame cellFrame: NSRect, in controlView: NSView) {
        drawingAntialiased(node?.drawsAntialiased == true) { super.drawInterior(withFrame: cellFrame, in: controlView) }
    }
    private var node: NodeView? { (controlView as? NSTextField)?.delegate as? NodeView }
    override func accessibilityAttributeNames() -> [NSAccessibility.Attribute] {
        super.accessibilityAttributeNames() + NodeView.ariaAttributes.filter { node?.ariaAttribute($0) != nil }.map { .init(rawValue: $0) }
            + ((controlView as? NSTextField)?.comboOwner != nil ? [.expanded] : [])
    }
    override func accessibilityAttributeValue(_ attribute: NSAccessibility.Attribute) -> Any? {
        if let value = (controlView as? NSTextField)?.comboboxAttribute(attribute) { return value }
        return node?.ariaAttribute(attribute.rawValue) ?? super.accessibilityAttributeValue(attribute)
    }
}

// @ref LLP 1115.002 D2 — a header's search input in the window's toolbar.
// The toolbar's search item holds a field (`NSSearchToolbarItem.searchField`,
// which SwiftUI gives a subclass of its own too), and that field is this
// node's: one of the node's own class with the node its delegate, so its
// value, its editing, its focus and every event are the input's as in the
// page. It is made here and never styled by the page, so the item draws
// and places it as its own. The page's field waits in the node meanwhile.
extension NodeView {
    /// Whether this input has a field the window's toolbar can host: a
    /// native search field. One the author draws (`appearance: none`) is
    /// theirs to draw. What decides that a header holding it is the bar's
    /// is exactly what `lendFieldToBar` then answers.
    var lendsFieldToBar: Bool { wantedFieldClass == .search && (pageField != nil ? field is NSSearchField : field is SearchField) }
    /// This search input's field for the window's toolbar, the node's own
    /// while it is there.
    func lendFieldToBar() -> NSSearchField? {
        guard lendsFieldToBar else { return nil }
        if pageField != nil { return field as? NSSearchField }
        guard let page = field as? SearchField else { return nil }
        let bar = SearchField(frame: .zero)
        (bar as NSTextField).delegate = self
        bar.formatter = TextInputFormatter(self)
        bar.stringValue = page.stringValue
        bar.isEnabled = page.isEnabled
        bar.isEditable = page.isEditable
        pageField = page
        field = bar
        syncFieldSide()
        return bar
    }
    /// A prompt's field for its alert's accessory view (AlertsMac.swift), lent
    /// as the toolbar's search field is: of the input's own kind, the node its
    /// delegate and its editor the session's, AppKit's to draw and place.
    func lendFieldToAlert() -> NSTextField? {
        guard pageField == nil, let page = field else { return nil }
        let lent = makeAlertField(like: page)
        pageField = page
        field = lent
        syncFieldSide()
        syncBarField()
        return lent
    }
    /// A field for an alert's accessory view, of the class this input's
    /// type wants there, holding what `field` holds.
    func makeAlertField(like field: NSTextField) -> NSTextField {
        let lent: NSTextField = wantedFieldClass.lentToAlert == .secure ? SecureField(frame: .zero) : Field(frame: .zero)
        lent.delegate = self
        lent.formatter = TextInputFormatter(self)
        lent.stringValue = field.stringValue
        lent.isEnabled = field.isEnabled
        lent.isEditable = field.isEditable
        lent.contentType = field.contentType // `autocomplete` (LLP 1102 §3.6)
        lent.cell?.isScrollable = true
        lent.cell?.wraps = false
        lent.cell?.usesSingleLineMode = true
        return lent
    }
    /// The page has its field again, holding what the toolbar's or the
    /// alert's held, in the page's look, which was not written meanwhile.
    func reclaimLentField() {
        guard let page = pageField else { return }
        if let bar = field, page.stringValue != bar.stringValue { page.stringValue = bar.stringValue }
        (field, pageField) = (page, nil)
        applyStyle(style)
        applyProps(set: [:], clear: [])
    }
    /// What the page says of the field the toolbar hosts: its control size,
    /// placeholder and names. Everything else of it is AppKit's.
    func syncBarField() {
        guard pageField != nil, let bar = field else { return }
        if !(bar is NSSearchField) || bar.window != nil { applyLentFieldControlSize() }
        if let words = props["placeholder"], !words.isEmpty, bar.placeholderString != words { bar.placeholderString = words }
        if bar.accessibilityIdentifier() != props["testId"] ?? "" { bar.setAccessibilityIdentifier(props["testId"]) }
        if bar.accessibilityLabel() != authoredLabel { bar.setAccessibilityLabel(authoredLabel) }
    }
    /// AppKit's `controlSize` on a native single-line field, for `layout <id>`.
    var fieldControlSizeObservation: String? {
        guard let field, isNativeTextControl else { return nil }
        return field.controlSize.exactName
    }
}
#endif
