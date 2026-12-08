// @ref LLP 1069.011.001 D1–D17 and §6: NSButton as it is, including reported stand-ins.
#if os(macOS)
import AppKit

/// The same AppKit configuration is used for measurement and presentation.
enum ButtonConfigurationMac {
    static func look(_ face: ButtonFace) -> (name: String, standIn: Bool) {
        face.macMenuRow ? ("borderless", false) : ButtonFace.drawn(face.macos)
    }

    static func menuSize(_ face: ButtonFace, button: NSButton) -> NSSize {
        var size: NSSize
        if button.image != nil {
            size = button.fittingSize
        } else {
            size = (button.title as NSString).size(withAttributes: [.font: button.font ?? titleFont(face, button: button)])
            size.width = ceil(size.width)
        }
        let rows = face.rows.button
        func padding(_ side: String) -> CGFloat { CGFloat(rows["padding_" + side]?.number ?? 0) }
        return NSSize(width: size.width + padding("left") + padding("right"),
                      height: size.height + padding("top") + padding("bottom"))
    }
    private static func titleFont(_ face: ButtonFace, button: NSButton) -> NSFont {
        font(NSFont.systemFont(ofSize: NSFont.systemFontSize(for: button.controlSize)), rows: face.rows.title)
    }
    static func weight(_ value: Int) -> NSFont.Weight { TextEngine.namedWeight(value) }
    static func font(_ incoming: NSFont, rows: NodeStyle) -> NSFont {
        guard rows["font_size"] != nil || rows["font_weight"] != nil else { return incoming }
        let size = rows["font_size"]?.number.map { CGFloat($0) } ?? incoming.pointSize
        let value = rows["font_weight"]?.number.map(Int.init) ?? TextEngine.controlWeight(incoming)
        return TextEngine.cssWeight(value, size: size) { NSFont.systemFont(ofSize: size, weight: weight($0)) }
    }
    static func color(_ value: BatchValue?, appearance: NSAppearance, accent: NSColor?) -> NSColor? {
        let dark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        let contrast = appearance.name == .accessibilityHighContrastAqua || appearance.name == .accessibilityHighContrastDarkAqua
        return value?.cgColor(dark: dark, contrast: contrast, tint: accent).map { NSColor(cgColor: $0) ?? .controlTextColor }
    }
    /// A numeric radius can exactly describe the capsule preset. AppKit has
    /// no public numeric radius for its rounded-rectangle preset to match.
    static func capsuleRadius(_ face: ButtonFace, size: NSSize) -> Bool {
        let names = ["top_left", "top_right", "bottom_right", "bottom_left"]
        let radii = names.compactMap { face.rows.button["border_radius_" + $0]?.number }
        guard radii.count == 4, let radius = radii.first, radii.allSatisfy({ $0 == radius }), size.width > 0, size.height > 0 else { return false }
        return radius >= Double(min(size.width, size.height) / 2)
    }
    static func corners(_ face: ButtonFace, to button: NSButton, size: @autoclosure () -> NSSize) {
        guard #available(macOS 26.0, *), LinkedDesign.liquidGlass else { return }
        let radiusAuthored = face.rows.button.keys.contains { $0.hasPrefix("border_radius_") }
        // A radius wins over the named style, including an unsupported radius.
        button.borderShape = radiusAuthored
            ? (capsuleRadius(face, size: size()) ? .capsule : .automatic)
            : (face.rows.button["control_corner_style"]?.string == "capsule" ? .capsule : .automatic)
    }
    /// An image-only borderless target uses the push button's height on
    /// both axes. Authored padding replaces each side's share of that space.
    static func imageSizing(_ face: ButtonFace, button: NSButton) -> (size: NSSize, padding: NSEdgeInsets)? {
        guard !button.isBordered, button.imagePosition == .imageOnly, button.image != nil else { return nil }
        let glyph = button.fittingSize
        button.isBordered = true
        let target = button.fittingSize.height
        button.isBordered = false
        let horizontal = max(0, target - glyph.width) / 2, vertical = max(0, target - glyph.height) / 2
        func side(_ name: String) -> CGFloat? { face.rows.button["padding_" + name]?.number.map { CGFloat($0) } }
        let top = side("top"), right = side("right"), bottom = side("bottom"), left = side("left")
        let hasHorizontal = left != nil || right != nil, hasVertical = top != nil || bottom != nil
        let padding = NSEdgeInsets(top: top ?? vertical, left: left ?? horizontal, bottom: bottom ?? vertical, right: right ?? horizontal)
        let size = NSSize(width: glyph.width + padding.left + padding.right, height: glyph.height + padding.top + padding.bottom)
        // Without an inset on an axis, AppKit centres the image in the
        // whole box, including when an authored dimension makes it smaller.
        return (size, NSEdgeInsets(top: hasVertical ? padding.top : 0, left: hasHorizontal ? padding.left : 0,
            bottom: hasVertical ? padding.bottom : 0, right: hasHorizontal ? padding.right : 0))
    }
    @discardableResult
    static func apply(_ face: ButtonFace, to button: NSButton, appearance: NSAppearance, accent: NSColor?, destructive: Bool = false, red: Bool = false) -> (look: String, glass: Bool) {
        let rows = face.rows
        var look = Self.look(face).name
        var glass = false
        if look == "glass" || look == "glass-accent" {
            if #available(macOS 26.0, *), LinkedDesign.liquidGlass { button.bezelStyle = .glass; glass = true }
            else { look = look == "glass" ? "push" : "push-accent" }
        }
        if !glass { button.bezelStyle = .push }
        button.appearance = appearance
        button.isBordered = look != "borderless"
        button.applyExactControlSize(rows.button["control_size"]?.string)
        let titleFont = Self.titleFont(face, button: button)
        button.font = titleFont
        // The destructive role (LLP 1116.008): AppKit's own flag, which is all it draws on a plain push button of
        // the system's, and the platform's red where the author painted no accent: the accent look's bezel (AppKit's
        // white title on it), else the ink.
        button.hasDestructiveAction = destructive
        button.bezelColor = color(rows.button["background_color"], appearance: appearance, accent: accent)
            ?? (look.hasSuffix("-accent") ? (red ? .systemRed : accent ?? .controlAccentColor) : nil)
        let authored = color(rows.title["text_color"], appearance: appearance, accent: accent)
        let foreground = authored ?? (red && !look.hasSuffix("-accent") ? NSColor.systemRed : nil)
        // SwiftUI's `.plain` draws in the label colour, `.borderless` in the
        // accent; the table draws both borderless, so the name tells them
        // apart (LLP 1115 wave 1). An authored colour wins over either.
        // (The destructive red is `foreground` above, where the author painted no title.)
        let platformInk: NSColor? = look != "borderless" ? nil : face.style == "plain" || face.macMenuRow ? .labelColor : (accent ?? .controlAccentColor)
        button.contentTintColor = foreground ?? platformInk
        button.title = face.title ?? ""
        // A menu face's CSS direction sets both ends, since AppKit's logical
        // image positions would otherwise use the control's UI direction.
        let rtl = face.macMenuRow ? rows.title["direction"]?.string == "rtl" : button.userInterfaceLayoutDirection == .rightToLeft
        let align = alignment(rows.title["text_align"]?.string ?? (face.macMenuRow ? "start" : nil), rtl: rtl)
        // Keep the author's settings. AppKit still substitutes disabled ink
        // at draw time; observation reports that platform limitation (§6).
        if let foreground {
            let paragraph = NSMutableParagraphStyle()
            paragraph.alignment = align
            button.attributedTitle = NSAttributedString(string: face.title ?? "", attributes: [.font: titleFont, .foregroundColor: foreground, .paragraphStyle: paragraph])
        }
        let symbolFont = font(titleFont, rows: rows.symbol)
        let symbolWeight = rows.symbol["font_weight"]?.number.map(Int.init) ?? TextEngine.controlWeight(titleFont)
        let rendering = rows.symbol["symbol_rendering"]?.string
        let symbolTint = color(rows.symbol["tint_color"], appearance: appearance, accent: accent) ?? button.contentTintColor ?? .controlTextColor
        button.symbolConfiguration = FaceSymbol.configuration(NSImage.SymbolConfiguration(pointSize: symbolFont.pointSize, weight: weight(symbolWeight)), rendering: rendering, tint: symbolTint)
        // An svg-only icon's path (stage 9 A2): a template image at the symbol's point size.
        var image = face.symbol.flatMap { FaceSymbol.image($0, points: symbolFont.pointSize) }
        if face.symbol.map(FaceSymbol.isOriginal) != true, let tint = color(rows.symbol["tint_color"], appearance: appearance, accent: accent), let source = image {
            if face.symbol.map(FaceSymbol.isCustom) == true {
                image = FaceSymbol.tinted(source, tint) // (a path has no palette)
            } else {
                // Palette colours belong to the symbol, independently of the label.
                let config = button.symbolConfiguration!.applying(NSImage.SymbolConfiguration(paletteColors: [tint]))
                image = source.withSymbolConfiguration(config)
                image?.isTemplate = false
            }
        }
        if rendering != nil, face.symbol.map(FaceSymbol.isCustom) != true {
            image = image?.withSymbolConfiguration(button.symbolConfiguration!)
            if rendering != "monochrome" { image?.isTemplate = false }
        }
        button.image = image
        if image == nil { button.imagePosition = .noImage }
        else if face.title == nil { button.imagePosition = .imageOnly }
        else {
            switch face.placement ?? (face.leading ? "leading" : "trailing") {
            case "trailing": button.imagePosition = face.macMenuRow ? (rtl ? .imageLeft : .imageRight) : .imageTrailing
            case "top": button.imagePosition = .imageAbove
            case "bottom": button.imagePosition = .imageBelow
            default: button.imagePosition = face.macMenuRow ? (rtl ? .imageRight : .imageLeft) : .imageLeading
            }
        }
        // imagePosition rewrites the cell alignment; the authored alignment wins last.
        button.alignment = align
        button.lineBreakMode = .byTruncatingTail
        corners(face, to: button, size: button.fittingSize)
        if let cell = button.cell as? NativeButtonCellMac {
            cell.imagePadding = face.macMenuRow ? nil : imageSizing(face, button: button)?.padding
        }
        return (look, glass)
    }
    static func alignment(_ value: String?, rtl: Bool) -> NSTextAlignment {
        switch value {
        case "left": return .left
        case "right": return .right
        case "start": return rtl ? .right : .left
        case "end": return rtl ? .left : .right
        default: return .center
        }
    }
    static func observation(_ face: ButtonFace, button: NSButton) -> [String: Any] {
        let rows = face.rows
        func row(_ authored: Bool, _ drawn: Any, _ standIn: String? = nil) -> [String: Any] {
            var result: [String: Any] = ["authored": authored, "drawn": drawn]
            if let standIn { result["standIn"] = standIn }
            return result
        }
        var shape = "automatic"
        if #available(macOS 26.0, *) { shape = String(describing: button.borderShape) }
        let radiusAuthored = rows.button.keys.contains { $0.hasPrefix("border_radius_") }
        let size = button.alignmentRect(forFrame: button.frame).size
        let preset = capsuleRadius(face, size: size)
        let modern = { if #available(macOS 26.0, *) { return LinkedDesign.liquidGlass }; return false }()
        let corner = rows.button["control_corner_style"]?.string
        var result: [String: Any] = [
            "gap": row(rows.imageGap != nil, "NSButton image spacing", rows.imageGap == nil ? nil : "NSButton has no image gap field"),
            "subtitle": row(face.subtitle != nil, "title only", face.subtitle == nil ? nil : "NSButton has no subtitle field; subtitle omitted"),
            "font-size": row(rows.title["font_size"] != nil, button.font?.pointSize ?? 0),
            "font-weight": row(rows.title["font_weight"] != nil, button.font.map(TextEngine.controlWeight) ?? 400),
            "color": row(rows.title["text_color"] != nil, button.isEnabled ? (button.contentTintColor?.description ?? "platform") : NSColor.disabledControlTextColor.description,
                button.isEnabled || rows.title["text_color"] == nil ? nil : "AppKit substitutes disabledControlTextColor despite authored contentTintColor and attributed title"),
            "white-space": row(rows.title["white_space"] != nil, "nowrap", rows.title["white_space"]?.string == "nowrap" ? nil : "NSButton push titles do not wrap"),
            "line-clamp": row(rows.title["line_clamp"] != nil, 1, rows.title["line_clamp"]?.number == 1 ? nil : "NSButton push titles have one line"),
            "text-align": row(rows.title["text_align"] != nil, button.alignment.rawValue),
            "-exact-control-size": row(rows.button["control_size"] != nil, String(describing: button.controlSize)),
            "-exact-corner-style": row(corner != nil, shape, corner == nil || (corner == "capsule" && modern && !radiusAuthored) ? nil : "NSButton keeps its preset shape; numeric radius takes precedence"),
            "border-radius": row(radiusAuthored, shape, !radiusAuthored || (modern && preset) ? nil : "NSButton has only preset border shapes; numeric radius unavailable"),
            "symbol.font-size": row(rows.symbol["font_size"] != nil, rows.symbol["font_size"]?.number ?? Double(button.font?.pointSize ?? 0)),
            "symbol.font-weight": row(rows.symbol["font_weight"] != nil, rows.symbol["font_weight"]?.number ?? Double(button.font.map(TextEngine.controlWeight) ?? 400)),
            "symbol.-exact-tint-color": row(rows.symbol["tint_color"] != nil, button.image?.isTemplate == false ? "original" : "title",
                button.isEnabled || (rows.symbol["tint_color"] == nil && rows.title["text_color"] == nil) || button.image == nil ? nil : "AppKit dims the disabled image despite its authored colour")
        ]
        for side in ["top", "right", "bottom", "left"] {
            let key = "padding_" + side, value = rows.button[key]
            if face.macMenuRow {
                let authored: Bool
                if case .array(let written)? = rows.button["written"] { authored = written.contains(.string(key)) }
                else { authored = false }
                result["padding-" + side] = row(authored, value?.number ?? 0)
            } else if !button.isBordered, button.imagePosition == .imageOnly, button.image != nil, let padding = value?.number {
                result["padding-" + side] = row(true, padding)
            } else {
                result["padding-" + side] = row(value != nil, "NSButton default insets", value == nil ? nil : "NSButton has no content inset field; authored padding ignored")
            }
        }
        return result
    }
}
#endif
