#if os(macOS) || os(iOS)
import XCTest
@testable import ExactKit
@testable import ExactControls
#if os(macOS)
import AppKit
#else
import UIKit
#endif

final class SelectSizingTests: XCTestCase {
    func testSelectSizingFollowsTheShownValueOrTheWidestOption() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let p = Presenter()
        var menu = SelectMenu(options: [.init(value: "off", label: "Off", disabled: false),
                                        .init(value: "stop", label: "Until I stop", disabled: false)], chosen: 0)
        p.selectOptions = { _ in menu }
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "control", "props": ["type": "select"], "handlers": ["input", "change"]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0],
            ["op": "roots", "ids": [1]],
        ]))
        let node = try XCTUnwrap(p.views[1]), control = try XCTUnwrap(p.controls.controls[1])
        func size() -> CGSize {
            #if os(macOS)
            return p.controls.naturalSize(control)
            #else
            return p.controls.naturalSize(control, node)
            #endif
        }
        func sizing(_ value: String?) {
            let style: [String: Any] = value.map { ["field_sizing": $0, "written": ["field_sizing"]] } ?? [:]
            p.apply(wireBatch([["op": "style", "id": 1, "style": style]]))
        }
        let defaultSize = size()
        sizing("fixed")
        let fixed = size()
        sizing("content")
        let short = size()
        XCTAssertLessThan(short.width, fixed.width)
        XCTAssertEqual(defaultSize, fixed, "a select fits its widest option unless field-sizing is content")
        #if os(macOS)
        let reference = NSPopUpButton(frame: .zero, pullsDown: false)
        reference.addItem(withTitle: "Off")
        XCTAssertEqual(short.width, ceil(reference.cell!.cellSize.width))
        #else
        var configuration = UIButton.Configuration.plain()
        configuration.indicator = .popup
        configuration.contentInsets = .zero
        let reference = UIButton(configuration: configuration)
        reference.showsMenuAsPrimaryAction = true
        reference.changesSelectionAsPrimaryAction = true
        reference.menu = UIMenu(children: menu.options.enumerated().map { index, option in
            UIAction(title: option.label, state: index == 0 ? .on : .off) { _ in }
        })
        XCTAssertEqual(short.width, ceil(reference.intrinsicContentSize.width))
        #endif
        var heard: [String] = []
        p.onControlValue = { _, value, input, change in
            if input { heard.append("input:\(value)") }
            if change { heard.append("change:\(value)") }
            menu.chosen = menu.options.firstIndex { $0.value == value }
        }
        XCTAssertNil(p.controls.type(node, "stop")?["error"])
        XCTAssertGreaterThan(size().width, short.width)
        XCTAssertEqual(heard, ["input:stop", "change:stop"])
        sizing("fixed")
        XCTAssertEqual(size(), fixed)
        XCTAssertNil(p.controls.type(node, "off")?["error"])
        XCTAssertEqual(size(), fixed)
        sizing("content")
        XCTAssertEqual(size(), short)

        // A choice without a bound-value update still changes the shown title.
        p.onControlValue = { _, _, _, _ in }
        p.controls.reportMeasured()
        var reported: CGSize?
        p.onIntrinsic = { sizes in reported = sizes.first { $0.0 == 1 }?.1 }
        XCTAssertNil(p.controls.type(node, "stop")?["error"])
        XCTAssertGreaterThan(size().width, short.width)
        p.controls.reportMeasured()
        XCTAssertEqual(reported, size(), "the new title's size reaches layout even without a bound-value write")
        menu = SelectMenu()
        var batch = wireBatch([])
        batch.controls = true
        p.apply(batch)
        XCTAssertGreaterThan(size().height, 0)
        XCTAssertGreaterThanOrEqual(size().width, 0)
    }

    #if os(iOS)
    /// Diary acd9fff0: an `aria-label` or `aria-labelledby` on a `select`
    /// replaces the UIButton's spoken title on iOS, so expose the chosen option
    /// as `accessibilityValue` while keeping unlabelled selects nil to avoid
    /// reading the choice twice.
    func testLabelledSelectExposesItsChosenOptionAsAccessibilityValue() throws {
        let p = Presenter()
        var menu = SelectMenu(options: [.init(value: "off", label: "Off", disabled: false),
                                        .init(value: "stop", label: "Until I stop", disabled: false)], chosen: 0)
        p.selectOptions = { _ in menu }
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "view"],
            ["op": "create", "id": 2, "kind": "control", "props": ["type": "select"], "handlers": ["input", "change"]],
            ["op": "create", "id": 3, "kind": "text", "props": ["id": "lbl", "text": "Course"]],
            ["op": "children", "id": 1, "ids": [2, 3]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 300.0, "h": 100.0],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0],
            ["op": "frame", "id": 3, "x": 0.0, "y": 50.0, "w": 200.0, "h": 30.0],
            ["op": "roots", "ids": [1]],
        ]))
        let node = try XCTUnwrap(p.views[2]), control = try XCTUnwrap(p.controls.controls[2])
        XCTAssertNil(control.accessibilityLabel)
        XCTAssertNil(control.accessibilityValue, "unlabelled select keeps value nil so VoiceOver speaks the title once")

        p.apply(wireBatch([["op": "props", "id": 2, "set": ["accessibilityLabel": "Repeat"]]]))
        XCTAssertEqual(control.accessibilityLabel, "Repeat")
        XCTAssertEqual(control.accessibilityValue, "Off")

        p.onControlValue = { _, value, _, _ in
            menu.chosen = menu.options.firstIndex { $0.value == value }
        }
        XCTAssertNil(p.controls.type(node, "stop")?["error"])
        XCTAssertEqual(control.accessibilityLabel, "Repeat")
        XCTAssertEqual(control.accessibilityValue, "Until I stop")

        p.apply(wireBatch([["op": "props", "id": 2, "clear": ["accessibilityLabel"]]]))
        XCTAssertNil(control.accessibilityLabel)
        XCTAssertNil(control.accessibilityValue)

        p.apply(wireBatch([["op": "props", "id": 2, "set": ["accessibilityLabelledBy": "lbl"]]]))
        p.syncAccessibility()
        XCTAssertEqual(control.accessibilityLabel, "Course")
        XCTAssertEqual(control.accessibilityValue, "Until I stop")
    }
    #endif

    /// LLP 1069.011.001 D8 (#3641): `-exact-control-size` updates `NSPopUpButton`
    /// on macOS and `UIButton.Configuration.buttonSize` on iOS even when the
    /// select's menu is unchanged, preserving selection and restoring on clear.
    func testSelectControlSizeUpdatesWithoutChangingOptionsAndRestoresDefault() throws {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let p = Presenter()
        let menu = SelectMenu(options: [.init(value: "off", label: "Off", disabled: false),
                                        .init(value: "stop", label: "Until I stop", disabled: false)], chosen: 1)
        p.selectOptions = { _ in menu }
        p.apply(wireBatch([
            ["op": "create", "id": 1, "kind": "control", "props": ["type": "select"], "handlers": ["change"]],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 200.0, "h": 40.0],
            ["op": "roots", "ids": [1]],
        ]))
        let node = try XCTUnwrap(p.views[1]), control = try XCTUnwrap(p.controls.controls[1])
        func natural() -> CGSize {
            #if os(macOS)
            return p.controls.naturalSize(control)
            #else
            return p.controls.naturalSize(control, node)
            #endif
        }
        func setSize(_ name: String?, fieldSizing: String? = nil, fontSize: Double? = nil) {
            var style: [String: Any] = [:]
            var written: [String] = []
            if let name { style["control_size"] = name; written.append("control_size") }
            if let fieldSizing { style["field_sizing"] = fieldSizing; written.append("field_sizing") }
            if let fontSize { style["font_size"] = fontSize; written.append("font_size") }
            if !written.isEmpty { style["written"] = written }
            p.apply(wireBatch([["op": "style", "id": 1, "style": style]]))
        }

        let baseline = natural()
        #if os(macOS)
        let popup = try XCTUnwrap(control as? NSPopUpButton)
        setSize("mini")
        let mini = natural()
        XCTAssertEqual(popup.controlSize, .mini)
        XCTAssertEqual(popup.titleOfSelectedItem, "Until I stop")
        XCTAssertEqual(p.controls.observation(node)?["controlSize"] as? String, "mini")

        setSize("large")
        let large = natural()
        XCTAssertEqual(popup.controlSize, .large)
        XCTAssertEqual(popup.titleOfSelectedItem, "Until I stop")
        XCTAssertLessThan(mini.height, baseline.height)
        XCTAssertGreaterThan(large.height, baseline.height)
        XCTAssertLessThan(mini.width, large.width)

        // field-sizing: content probe also respects controlSize and font.
        setSize("mini", fieldSizing: "content")
        let miniContent = natural()
        setSize("large", fieldSizing: "content")
        let largeContent = natural()
        XCTAssertLessThan(miniContent.width, largeContent.width)

        // Authored font-size wins over the control-size system font while
        // keeping controlSize on the chrome, and clearing restores cleanly.
        setSize("small")
        let smallDefaultWidth = natural().width
        XCTAssertEqual(popup.controlSize, .small)
        XCTAssertEqual(popup.font?.pointSize, NSFont.systemFontSize(for: .small))

        setSize("small", fontSize: 20)
        XCTAssertEqual(popup.controlSize, .small)
        XCTAssertEqual(popup.font?.pointSize, 20)
        XCTAssertGreaterThan(natural().width, smallDefaultWidth)

        // Clearing font-size while keeping control_size restores the small system font.
        setSize("small")
        XCTAssertEqual(popup.controlSize, .small)
        XCTAssertEqual(popup.font?.pointSize, NSFont.systemFontSize(for: .small))

        setSize(nil)
        XCTAssertEqual(popup.controlSize, .regular)
        XCTAssertEqual(popup.font?.pointSize, NSFont.systemFontSize(for: .regular))
        XCTAssertEqual(natural(), baseline)

        // ControlsMac re-reports a mark when its control_size, font_size, or kind
        // changes even when naturalSize stays equal, so kernel mark_reports migrates keys.
        let pm = Presenter()
        var markReports: [(UInt32, CGSize?)] = []
        pm.onIntrinsic = { markReports.append(contentsOf: $0) }
        pm.apply(wireBatch([
            ["op": "create", "id": 2, "kind": "control", "props": ["type": "checkbox"],
             "style": ["font_size": 30.0]],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 30.0, "h": 30.0],
            ["op": "roots", "ids": [2]],
        ]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 1)
        markReports.removeAll()
        // Switching from unsized (30pt parent font) to "medium" (13pt AppKit font)
        // keeps .regular and the same AppKit size, but changes the kernel mark key.
        pm.apply(wireBatch([["op": "style", "id": 2, "style": ["control_size": "medium", "font_size": 13.0, "written": ["control_size"]]]]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 1, "computed font_size change re-reports even when controlSize and AppKit size match")
        markReports.removeAll()
        pm.apply(wireBatch([["op": "style", "id": 2, "style": ["control_size": "large", "font_size": 13.0, "written": ["control_size"]]]]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 1, "control_size key change re-reports even if AppKit size matches")
        markReports.removeAll()
        pm.apply(wireBatch([["op": "style", "id": 2, "style": ["control_size": "large", "font_size": 13.0, "written": ["control_size"]]]]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 0, "unchanged control_size, font_size and geometry suppresses redundant report")
        pm.apply(wireBatch([["op": "props", "id": 2, "set": ["type": "radio"]]]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 1, "kind change re-reports even if checkbox and radio share geometry")
        #else
        let button = try XCTUnwrap(control as? UIButton)
        // A native hatch's buttonSize on an unsized select holds across style passes,
        // is captured on first authored override, and is restored on clear.
        var hatchConfig = try XCTUnwrap(button.configuration)
        hatchConfig.buttonSize = .large
        button.configuration = hatchConfig
        setSize(nil, fieldSizing: "content")
        XCTAssertEqual(button.configuration?.buttonSize, .large, "unsized pass leaves hatch buttonSize intact")
        setSize("small")
        XCTAssertEqual(button.configuration?.buttonSize, .small)
        setSize(nil)
        XCTAssertEqual(button.configuration?.buttonSize, .large, "clearing authored size restores hatch buttonSize")
        hatchConfig = try XCTUnwrap(button.configuration)
        hatchConfig.buttonSize = UIButton.Configuration.plain().buttonSize
        button.configuration = hatchConfig

        setSize("mini")
        let mini = natural()
        XCTAssertEqual(button.configuration?.buttonSize, .mini)
        XCTAssertEqual(button.currentTitle, "Until I stop")
        XCTAssertEqual(p.controls.observation(node)?["buttonSize"] as? String, "mini")

        setSize("small")
        XCTAssertEqual(button.configuration?.buttonSize, .small)
        XCTAssertEqual(p.controls.observation(node)?["buttonSize"] as? String, "small")

        setSize("large")
        let large = natural()
        XCTAssertEqual(button.configuration?.buttonSize, .large)
        XCTAssertEqual(button.currentTitle, "Until I stop")
        XCTAssertEqual(p.controls.observation(node)?["buttonSize"] as? String, "large")
        XCTAssertLessThan(mini.height, large.height)

        setSize(nil)
        XCTAssertEqual(button.configuration?.buttonSize, UIButton.Configuration.plain().buttonSize)
        XCTAssertEqual(natural(), baseline)

        // On iOS, changing a checkbox's kind to radio re-reports even though both
        // measure 22x22, while changing -exact-control-size on a UIKit mark stays
        // quiet because Column::Ios shares one mark key across control sizes.
        let pm = Presenter()
        var markReports: [(UInt32, CGSize?)] = []
        pm.onIntrinsic = { markReports.append(contentsOf: $0) }
        pm.apply(wireBatch([
            ["op": "create", "id": 2, "kind": "control", "props": ["type": "checkbox"],
             "style": ["control_size": "small", "written": ["control_size"]]],
            ["op": "frame", "id": 2, "x": 0.0, "y": 0.0, "w": 30.0, "h": 30.0],
            ["op": "roots", "ids": [2]],
        ]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 1)
        markReports.removeAll()
        pm.apply(wireBatch([["op": "style", "id": 2, "style": ["control_size": "large", "written": ["control_size"]]]]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 0, "UIKit mark size is independent of control_size")
        pm.apply(wireBatch([["op": "style", "id": 2, "style": ["control_size": "large", "font_size": 17.0, "written": ["control_size"]]]]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 1, "computed font_size change re-reports so kernel mark_reports migrates keys")
        markReports.removeAll()
        pm.apply(wireBatch([["op": "props", "id": 2, "set": ["type": "radio"]]]))
        pm.controls.reportMeasured()
        XCTAssertEqual(markReports.count, 1, "kind change re-reports even when checkbox and radio share 22x22")
        #endif
    }
}
#endif
