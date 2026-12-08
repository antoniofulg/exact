#if os(iOS)
import PhotosUI
import XCTest
@testable import ExactMediaPicker

/// The photo picker swiped down (LLP 1069.002 D8): `PHPickerViewController`
/// sends `didFinishPicking` only for a pick or its close button, so the swipe
/// reaches the input as a cancel through the sheet's presentation, once. Until
/// it does, `Picker` keeps the input marked open and refuses its next
/// `showPicker`.
final class MediaPickerSwipeIOSTests: XCTestCase {
    func testASwipedDownPickerAnswersACancelOnce() throws {
        guard let scene = hostedWindowScene() else { throw missing("scene", "the picker is presented over a window's controller") }
        let window = UIWindow(windowScene: scene)
        window.frame = scene.coordinateSpace.bounds
        let root = UIViewController()
        window.rootViewController = root
        window.makeKeyAndVisible()
        defer { window.isHidden = true }

        var answers: [(files: [(url: URL, name: String)], failure: String?)] = []
        MediaPicker().present(over: root, accept: ["image/*"], multiple: true) { answers.append(($0, $1)) }
        // UIKit presents the picker once its out-of-process view connects: seconds later on a cold simulator.
        waitFor("the picker's sheet to go up", facts: { "presented: \(String(describing: root.presentedViewController))" }) {
            root.presentedViewController is PHPickerViewController && root.transitionCoordinator == nil
        }
        let picker = try XCTUnwrap(root.presentedViewController as? PHPickerViewController)
        let sheet = try XCTUnwrap(picker.presentationController)

        // What UIKit does when the person swipes the sheet down: the sheet goes,
        // and only its presentation's delegate hears of it.
        root.dismiss(animated: false)
        sheet.delegate?.presentationControllerDidDismiss?(sheet)
        XCTAssertEqual(answers.count, 1, "the swipe answers the input (the sheet's delegate: \(String(describing: sheet.delegate)))")
        XCTAssertEqual(answers.first?.files.count, 0, "with no files: a cancel")
        XCTAssertNil(answers.first?.failure, "a cancel, not a failure")

        picker.delegate?.picker(picker, didFinishPicking: [])
        XCTAssertEqual(answers.count, 1, "a finish after the swipe answers nothing more")
    }
}
#endif
