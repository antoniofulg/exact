#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactDialogs
@testable import ExactNavigation

/// LLP 1141.004 D6: a `dialog` that is UIKit's sheet and whose first child is
/// a `header` of a heading and its buttons shows that header as the sheet's
/// navigation bar, as a hand-built form sheet does: the heading the title,
/// the closing button leading, the prominent action trailing. A header the
/// bar cannot show whole stays in the page. UIKit, so a simulator runs it:
/// bun host/apple/build.mjs --test --ios --only DialogBarIOSTests
final class DialogBarIOSTests: XCTestCase {
    private var window: UIWindow?
    private var kept: Presenter?

    override func tearDown() {
        if let p = kept, let controller = window?.rootViewController {
            p.menus.reset()
            spin { controller.presentedViewController == nil && !p.menus.inTransition }
        }
        window?.isHidden = true
        window = nil
        kept = nil
        super.tearDown()
    }

    private func spin(_ seconds: TimeInterval = 5, until done: () -> Bool) {
        let end = Date().addingTimeInterval(seconds)
        while !done(), Date() < end { RunLoop.main.run(mode: .default, before: Date().addingTimeInterval(0.02)) }
    }

    private func native(_ id: Int, _ props: [String: String], press: Bool) -> [[String: Any]] {
        [["op": "create", "id": id, "kind": "control", "handlers": press ? ["press"] : [],
          "props": ["type": "button", "accessibilityRole": "button"].merging(props) { $1 }, "style": ["appearance": "auto"]],
         ["op": "frame", "id": id, "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0]]
    }

    /// #1316's form: a page (1) and the dialog `invite` (2), whose header (30)
    /// holds Cancel (31, `command="close"` alone), the heading (32) and Invite
    /// (33, filled, pressed), then a field (3). `extra` adds a field to the
    /// header, which the bar has no object for.
    private func page(extra: Bool = false, in scene: UIWindowScene) throws -> (Presenter, UIViewController) {
        let p = Presenter()
        kept = p
        p.buttonFace = { id in
            var f = ButtonFace()
            f.title = [31: "Cancel", 33: "Invite"][id]
            if id == 33 { f.style = "filled" }
            return f
        }
        let controller = UIViewController()
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 400, height: 800)
        window.rootViewController = controller
        window.makeKeyAndVisible()
        p.viewport.frame = controller.view.bounds
        controller.view.addSubview(p.viewport)
        self.window = window
        var ops: [[String: Any]] = [
            ["op": "create", "id": 1, "kind": "view", "props": ["id": "page"], "handlers": []],
            ["op": "frame", "id": 1, "x": 0.0, "y": 0.0, "w": 400.0, "h": 800.0],
            ["op": "create", "id": 2, "kind": "view", "handlers": [],
             "props": ["id": "invite", "semanticTag": "dialog", "accessibilityRole": "dialog", "accessibilityLabelledBy": "invite-title"]],
            ["op": "frame", "id": 2, "x": 0.0, "y": 300.0, "w": 400.0, "h": 160.0],
            ["op": "create", "id": 30, "kind": "view", "props": ["semanticTag": "header"], "handlers": []],
            ["op": "frame", "id": 30, "x": 0.0, "y": 0.0, "w": 400.0, "h": 44.0],
            ["op": "create", "id": 32, "kind": "text", "props": ["text": "Invite people", "id": "invite-title", "accessibilityRole": "heading"], "handlers": []],
            ["op": "frame", "id": 32, "x": 100.0, "y": 10.0, "w": 200.0, "h": 24.0],
            ["op": "create", "id": 3, "kind": "input", "props": ["id": "email"], "handlers": ["input"]],
            ["op": "frame", "id": 3, "x": 20.0, "y": 60.0, "w": 360.0, "h": 40.0],
            ["op": "create", "id": 34, "kind": "input", "props": ["id": "filter"], "handlers": ["input"]],
            ["op": "frame", "id": 34, "x": 20.0, "y": 0.0, "w": 60.0, "h": 40.0],
        ]
        ops += native(31, ["commandfor": "invite", "command": "close"], press: false)
        ops += native(33, [:], press: true)
        ops += [["op": "children", "id": 30, "ids": extra ? [31, 32, 34, 33] : [31, 32, 33]],
                ["op": "children", "id": 2, "ids": [30, 3]],
                ["op": "children", "id": 1, "ids": [2]], ["op": "roots", "ids": [1]]]
        p.apply(wireBatch(ops))
        return (p, controller)
    }

    private static var scene: UIWindowScene? { UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first }

    func testTheHeaderIsTheSheetsBarWithCancelLeadingAndTheActionTrailing() throws {
        guard let scene = Self.scene else { throw missing("scene", "a sheet presents only in a scene's window") }
        let (p, controller) = try page(in: scene)
        p.dialogCommand("showModal", "invite")
        spin { controller.presentedViewController?.viewIfLoaded?.window != nil && !p.menus.inTransition }
        let nav = try XCTUnwrap(controller.presentedViewController as? UINavigationController, "the sheet is a navigation controller")
        let sheet = try XCTUnwrap(nav.topViewController as? DialogSheetController)
        XCTAssertFalse(nav.isNavigationBarHidden, "its bar shows")
        XCTAssertNotNil(nav.sheetPresentationController, "still UIKit's sheet")
        XCTAssertTrue(nav.view.accessibilityViewIsModal, "VoiceOver stays in the sheet, its bar included")
        let item = sheet.navigationItem
        XCTAssertEqual(item.title, "Invite people")
        XCTAssertEqual(item.largeTitleDisplayMode, .never, "a heading with no level is an inline title")
        XCTAssertEqual(item.leftBarButtonItems?.map(\.title), ["Cancel"])
        XCTAssertEqual(item.rightBarButtonItems?.map(\.title), ["Invite"])
        if #available(iOS 26.0, *) { XCTAssertEqual(item.rightBarButtonItems?.first?.style, .prominent, "the filled button is the prominent item") }
        let header = try XCTUnwrap(p.views[30])
        XCTAssertTrue(header.isHidden, "the header the bar stands for is not in the page")
        XCTAssertEqual((p.navigation as? NavigationHost)?.dialogBarCovers[30], .bar, "and takes no room")
        XCTAssertGreaterThan(sheet.scroller.adjustedContentInset.top, 0, "the dialog is laid out under the bar")
        XCTAssertEqual(try XCTUnwrap(p.views[2]).authoredLabel, "Invite people", "the hidden heading still names the dialog")

        // Invite hidden by `visibility` has no item, and the agent's tap on it is refused; shown, it is the item again.
        let invite = try XCTUnwrap(p.views[33])
        p.apply(wireBatch([["op": "style", "id": 33, "style": ["appearance": "auto", "visibility": "hidden"]]]))
        XCTAssertEqual(item.rightBarButtonItems?.count, 0)
        XCTAssertNotNil(p.navigation.activateChrome(invite)?["error"])
        p.apply(wireBatch([["op": "style", "id": 33, "style": ["appearance": "auto"]]]))
        XCTAssertEqual(item.rightBarButtonItems?.map(\.title), ["Invite"])
        XCTAssertFalse(nav.isNavigationBarHidden, "the bar stayed")

        // Cancel, which only closes the dialog, closes it from the bar.
        let cancel = try XCTUnwrap(item.leftBarButtonItems?.first)
        _ = (cancel.target as? NSObject)?.perform(cancel.action)
        spin { controller.presentedViewController == nil && !p.menus.inTransition }
        XCTAssertNil(controller.presentedViewController, "Cancel closed the sheet")
        XCTAssertFalse(header.isHidden, "the header is back in the closed dialog")
        XCTAssertNil((p.navigation as? NavigationHost)?.dialogBarCovers[30])
    }

    /// An `accent-color` written on a header's button is its item's own tint, a prominent item's
    /// fill (LLP 1069.011.000 D2), in light and dark. One written on the dialog is its bar's tint,
    /// and the items under only that one set none. The button carries the dialog's row as a
    /// control's inherited row, unwritten, which is not its own.
    func testAnAccentWrittenOnAButtonIsItsItemsTint() throws {
        guard let scene = Self.scene else { throw missing("scene", "a sheet presents only in a scene's window") }
        let (p, controller) = try page(in: scene)
        let pink: [String: Any] = ["sys": "systemPinkColor", "c": [[255, 45, 85, 255], [255, 55, 95, 255]]]
        let teal: [String: Any] = ["sys": "systemTealColor", "c": [[48, 176, 199, 255], [64, 200, 224, 255]]]
        p.apply(wireBatch([["op": "style", "id": 2, "style": ["accent_color": teal, "written": ["accent_color"]]],
                           ["op": "style", "id": 31, "style": ["appearance": "auto", "accent_color": teal]],
                           ["op": "style", "id": 33, "style": ["appearance": "auto", "accent_color": pink, "written": ["accent_color"]]]]))
        p.dialogCommand("showModal", "invite")
        spin { controller.presentedViewController?.viewIfLoaded?.window != nil && !p.menus.inTransition }
        let nav = try XCTUnwrap(controller.presentedViewController as? UINavigationController)
        let item = try XCTUnwrap(nav.topViewController?.navigationItem)
        let invite = try XCTUnwrap(item.rightBarButtonItems?.first), cancel = try XCTUnwrap(item.leftBarButtonItems?.first)
        if #available(iOS 26.0, *) { XCTAssertEqual(invite.style, .prominent) }
        for style in [UIUserInterfaceStyle.light, .dark] {
            let traits = UITraitCollection(userInterfaceStyle: style)
            let rgba = { (c: UIColor?) -> [Int] in
                var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
                _ = c?.resolvedColor(with: traits).getRed(&r, green: &g, blue: &b, alpha: &a)
                return [r, g, b, a].map { Int(($0 * 255).rounded()) }
            }
            XCTAssertEqual(rgba(invite.tintColor), rgba(.systemPink), "the prominent item's fill is its accent (\(style.rawValue))")
            XCTAssertEqual(rgba(nav.navigationBar.tintColor), rgba(.systemTeal), "the bar's tint is the dialog's accent (\(style.rawValue))")
        }
        XCTAssertNil(cancel.tintColor, "Cancel, under only the dialog's accent, takes the bar's tint")
        p.apply(wireBatch([["op": "style", "id": 33, "style": ["appearance": "auto", "accent_color": teal]]]))
        spin { item.rightBarButtonItems?.first?.tintColor == nil }
        XCTAssertNotNil(item.rightBarButtonItems?.first, "Invite is still in the bar")
        XCTAssertNil(item.rightBarButtonItems?.first?.tintColor, "with its own accent gone, the item takes the bar's")
    }

    func testAHeaderTheBarCannotShowWholeStaysInThePage() throws {
        guard let scene = Self.scene else { throw missing("scene", "a sheet presents only in a scene's window") }
        let (p, controller) = try page(extra: true, in: scene)
        p.dialogCommand("showModal", "invite")
        spin { controller.presentedViewController?.viewIfLoaded?.window != nil && !p.menus.inTransition }
        XCTAssertTrue(controller.presentedViewController is DialogSheetController, "no navigation controller: the dialog's sheet as before")
        XCTAssertFalse(try XCTUnwrap(p.views[30]).isHidden, "the header with its field is the dialog's content")
    }

    func testDialogBarBadgeUpdatesOnAppearanceChange() throws {
        guard let scene = Self.scene else { throw missing("scene", "a sheet presents only in a scene's window") }
        let (p, controller) = try page(in: scene)
        let original = p.buttonFace
        let face = ButtonFace(json: try JSONSerialization.data(withJSONObject: [
            "button": true, "symbol": "bell", "leading": true, "fits": true, "known": true,
            "itemBadge": [
                "text": NSNull(),
                "background": [[255, 0, 0, 255], [0, 0, 255, 255]],
                "style": ["width": 6, "height": 6, "border_radius_top_left": 3, "border_radius_top_right": 3,
                          "border_radius_bottom_right": 3, "border_radius_bottom_left": 3],
            ],
        ]))
        p.buttonFace = { $0 == 33 ? face : (original?($0) ?? ButtonFace()) }
        p.controls.facesChanged()
        p.dialogCommand("showModal", "invite")
        spin { controller.presentedViewController?.viewIfLoaded?.window != nil && !p.menus.inTransition }
        let nav = try XCTUnwrap(controller.presentedViewController as? UINavigationController)
        let bar = nav.navigationBar
        let window = try XCTUnwrap(bar.window)
        window.traitOverrides.userInterfaceStyle = .light
        window.updateTraitsIfNeeded()
        nav.view.layoutIfNeeded()
        waitForMainQueue()
        let item = try XCTUnwrap(nav.topViewController?.navigationItem.rightBarButtonItems?.first as? BadgeBarItem)
        waitFor("dialog badge painted in light mode") { item.badgeView.image != nil }
        func centerPixel() throws -> (UInt8, UInt8, UInt8, UInt8) {
            let cg = try XCTUnwrap(item.badgeView.image?.cgImage)
            return try XCTUnwrap(SharePictureCase.rgba(cg, x: cg.width / 2, y: cg.height / 2))
        }
        let lightPx = try centerPixel()
        XCTAssertGreaterThan(lightPx.0, 200, "light badge is red, got \(lightPx)")
        XCTAssertLessThan(lightPx.2, 50)
        window.traitOverrides.userInterfaceStyle = .dark
        window.updateTraitsIfNeeded()
        nav.view.layoutIfNeeded()
        waitFor("dialog badge repainted blue in dark mode") {
            guard let cg = item.badgeView.image?.cgImage,
                  let px = SharePictureCase.rgba(cg, x: cg.width / 2, y: cg.height / 2) else { return false }
            return px.2 > 200 && px.0 < 50
        }
        XCTAssertTrue(nav.topViewController?.navigationItem.rightBarButtonItems?.first === item)
    }

    /// LLP 1080.002 D5: the bar hides the heading it shows as its title, and UIKit's title is the heading's element,
    /// so `tree --ax` scoped to the heading (what `expect name` reads) finds the title UIKit draws: the whole of a
    /// title UIKit cuts to the bar's width, a title that changed, nothing once the sheet closes, and a large title.
    /// Its role is UIKit's, which iOS 27.2 can make static text.
    func testTheBarsTitleIsItsHeadingsAccessibleElement() throws {
        guard let scene = Self.scene else { throw missing("scene", "a sheet presents only in a scene's window") }
        guard Presenter.axRuntimeLoaded else { throw missing("accessibility", "UIKit exposes the bar's title through its accessibility runtime") }
        let (p, controller) = try page(in: scene)
        p.apply(wireBatch([["op": "props", "id": 32, "set": ["testId": "invite-title"]]]))
        func open() throws -> UINavigationController {
            p.dialogCommand("showModal", "invite")
            spin { controller.presentedViewController?.viewIfLoaded?.window != nil && !p.menus.inTransition }
            return try XCTUnwrap(controller.presentedViewController as? UINavigationController)
        }
        func title(_ words: String, file: StaticString = #filePath, line: UInt = #line) {
            waitFor("UIKit shows the title \(words)") {
                p.navigation.drawnTitles().contains { entry in
                    guard entry.id == 32, case .success(let view) = entry.title else { return false }
                    return (view as? UILabel)?.text == words
                }
            }
            let ax = p.axElements(roots: p.accessibilitySurfaces, scope: [32])
            let elements = ax["elements"] as? [[String: Any]] ?? []
            XCTAssertEqual((ax["coverage"] as? [String: Any])?["complete"] as? Bool, true, "\(ax)", file: file, line: line)
            XCTAssertEqual(elements.count, 1, "\(elements)", file: file, line: line)
            let element = elements.first
            XCTAssertEqual(element?["id"] as? UInt32, 32, file: file, line: line)
            XCTAssertEqual(element?["via"] as? String, "owner", file: file, line: line)
            XCTAssertEqual(element?["name"] as? String, words, file: file, line: line)
            XCTAssertEqual(element?["testId"] as? String, "invite-title", file: file, line: line)
        }
        _ = try open()
        title("Invite people")
        let long = "Invite people to the planning review for the whole team this quarter"
        p.apply(wireBatch([["op": "props", "id": 32, "set": ["text": long]]]))
        title(long)

        p.dialogCommand("close", "invite")
        spin { controller.presentedViewController == nil && !p.menus.inTransition }
        XCTAssertTrue(p.navigation.drawnTitles().isEmpty, "a closed sheet's bar shows no title")
        XCTAssertTrue((p.axElements(roots: p.accessibilitySurfaces, scope: [32])["elements"] as? [[String: Any]] ?? []).isEmpty)

        p.apply(wireBatch([["op": "props", "id": 32, "set": ["accessibilityHeadingLevel": "1"]]]))
        let nav = try open()
        XCTAssertEqual(nav.topViewController?.navigationItem.largeTitleDisplayMode, .always)
        title(long)
    }

    func testScopedAccessibilityCoverageIgnoresTheSheetsModalGapOutsideItsSiblings() throws {
        guard let scene = Self.scene else { throw missing("scene", "a sheet presents only in a scene's window") }
        let (p, controller) = try page(in: scene)
        p.apply(wireBatch([
            ["op": "create", "id": 4, "kind": "button", "handlers": ["press"], "props": ["testId": "open", "accessibilityLabel": "Open"]],
            ["op": "frame", "id": 4, "x": 20.0, "y": 20.0, "w": 100.0, "h": 40.0],
            ["op": "children", "id": 1, "ids": [4, 2]],
        ]))
        p.dialogCommand("showModal", "invite")
        spin { controller.presentedViewController?.viewIfLoaded?.window != nil && !p.menus.inTransition }
        let nav = try XCTUnwrap(controller.presentedViewController as? UINavigationController)
        let cancelItem = try XCTUnwrap(nav.topViewController?.navigationItem.leftBarButtonItems?.first)
        spin { RouteGeometry.shownBar(cancelItem.projectedControl(in: self.window)) != nil }

        func modalLimits(_ ax: [String: Any]) -> [[String: Any]] {
            let coverage = ax["coverage"] as? [String: Any] ?? [:]
            return (coverage["excluded"] as? [[String: Any]] ?? []).filter {
                ($0["reason"] as? String)?.hasPrefix("a modal view UIKit owns") == true
            }
        }

        let whole = p.axElements(roots: p.accessibilitySurfaces)
        XCTAssertFalse(modalLimits(whole).isEmpty, "whole-tree coverage still reports UIKit's modal container")
        XCTAssertEqual((whole["coverage"] as? [String: Any])?["complete"] as? Bool, false)

        let insideButton = p.axElements(roots: p.accessibilitySurfaces, scope: [31])
        XCTAssertTrue(modalLimits(insideButton).isEmpty, "a bar button inside the sheet is not covered by its sibling-hiding gap")
        if Presenter.axRuntimeLoaded {
            XCTAssertEqual((insideButton["coverage"] as? [String: Any])?["complete"] as? Bool, true)
            let elements = insideButton["elements"] as? [[String: Any]] ?? []
            let cancel = try XCTUnwrap(elements.first { $0["id"] as? UInt32 == 31 && $0["via"] as? String == "owner" })
            XCTAssertEqual(cancel["name"] as? String, "Cancel")
        }

        let insideBody = p.axElements(roots: p.accessibilitySurfaces, scope: [3])
        XCTAssertTrue(modalLimits(insideBody).isEmpty, "a control in the sheet body is not covered by its sibling-hiding gap")
        if Presenter.axRuntimeLoaded {
            XCTAssertEqual((insideBody["coverage"] as? [String: Any])?["complete"] as? Bool, true)
        }

        // The page behind the sheet is hidden by `accessibilityElementsHidden`, not a sibling of `nav.view`.
        let outsideButton = p.axElements(roots: p.accessibilitySurfaces, scope: [4])
        XCTAssertTrue((outsideButton["elements"] as? [[String: Any]] ?? []).isEmpty, "the button behind the sheet is hidden")
        XCTAssertTrue(modalLimits(outsideButton).isEmpty, "a view outside the modal's superview is not in its sibling gap")
        if Presenter.axRuntimeLoaded {
            XCTAssertEqual((outsideButton["coverage"] as? [String: Any])?["complete"] as? Bool, true)
        }
    }
}
#endif
