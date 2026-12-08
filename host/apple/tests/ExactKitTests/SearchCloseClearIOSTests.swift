#if os(iOS)
import UIKit
import XCTest
@testable import ExactKit
@testable import ExactNavigation

/// Minimized-bar clear edits and big-X close races for paired header search (LLP 1127.000 D2–D4).
extension SearchLevelsIOSTests {
    private final class TransitionSpy: NSObject, UINavigationControllerDelegate {
        var shows: [(controller: String, animated: Bool)] = []

        func navigationController(_ nav: UINavigationController, willShow viewController: UIViewController, animated: Bool) {
            shows.append((String(describing: type(of: viewController)), animated))
        }
    }

    /// Replays UIKit's measured clear-button sequence on a closed bar whose previous close kept its text:
    /// `textFieldShouldClear` -> `updateSearchResults` -> `textDidChange("")` (while `isActive == false`) ->
    /// `updateSearchResults` -> `textDidBeginEditing` -> `willPresent` -> `didPresent`.
    private func clearMinimizedBar(_ fixture: Fixture) {
        let search = fixture.search, controller = search.controller, bar = controller.searchBar
        let editor = search.bindEditor()
        XCTAssertFalse(controller.isActive, fixture.searchFacts)
        XCTAssertTrue(search.textFieldShouldClear(editor))
        bar.text = ""
        search.updateSearchResults(for: controller)
        search.searchBar(bar, textDidChange: "")
        search.updateSearchResults(for: controller)
        search.searchBarTextDidBeginEditing(bar)
        controller.isActive = true
        fixture.settle("the minimized clear opens an empty search")
    }

    func testMinimizedDetailSearchClearDeliversEmptyInputAndHidesResults() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: true)
        try fixture.navigate("/book/a")
        let book = try XCTUnwrap(fixture.split.detail.topViewController as? RouteController)
        let results = try XCTUnwrap(fixture.search.results)
        try fixture.openQuery("Fuji")
        XCTAssertTrue(fixture.split.detail.topViewController === results, fixture.searchFacts)
        XCTAssertTrue(results.visible, fixture.searchFacts)

        fixture.search.searchBarCancelButtonClicked(fixture.search.controller.searchBar)
        fixture.settle("the prevented close minimizes the bar with its query")
        XCTAssertFalse(fixture.search.controller.isActive)
        XCTAssertEqual(fixture.search.controller.searchBar.text, "Fuji")
        XCTAssertEqual(try fixture.value(), "Fuji")
        XCTAssertEqual(fixture.count("cancelCount"), 1)
        XCTAssertTrue(fixture.split.detail.topViewController === book, fixture.searchFacts)
        XCTAssertFalse(results.visible, fixture.searchFacts)

        clearMinimizedBar(fixture)
        XCTAssertTrue(fixture.search.controller.isActive, fixture.searchFacts)
        XCTAssertEqual(fixture.search.controller.searchBar.text, "")
        XCTAssertEqual(try fixture.value(), "")
        XCTAssertEqual(fixture.count("emptyEdits"), 1)
        XCTAssertFalse(results.visible, "clearing the minimized bar hides stale results: \(fixture.searchFacts)")
        XCTAssertTrue(fixture.split.detail.topViewController === book, "detail stays visible instead of stale results: \(fixture.searchFacts)")
    }

    func testMinimizedListLocalSearchClearDeliversEmptyInput() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: false)
        let search = fixture.search, bar = search.controller.searchBar
        let results = try XCTUnwrap(search.results)
        try fixture.openQuery("Fuji")
        XCTAssertTrue(results.visible, fixture.searchFacts)

        search.searchBarCancelButtonClicked(bar)
        fixture.settle("the prevented close keeps the text in the closed bar")
        XCTAssertFalse(search.controller.isActive)
        XCTAssertEqual(bar.text, "Fuji")

        // Move-time bar resets while `ownerMoving` are filtered for list-local paired search too
        fixture.split.searchState.beginOwnerMove()
        search.searchBar(bar, textDidChange: "")
        XCTAssertEqual(try fixture.value(), "Fuji", "ownerMoving filters move-time bar resets on list-local paired search")
        XCTAssertEqual(fixture.count("emptyEdits"), 0)
        fixture.split.searchState.ownerMoving = false

        clearMinimizedBar(fixture)
        XCTAssertTrue(search.controller.isActive, fixture.searchFacts)
        XCTAssertEqual(bar.text, "")
        XCTAssertEqual(try fixture.value(), "")
        XCTAssertEqual(fixture.count("emptyEdits"), 1)
        XCTAssertFalse(search.controller.showsSearchResultsController, fixture.searchFacts)
        XCTAssertFalse(results.visible, fixture.searchFacts)
    }

    func testEditAndFocusImmediatelyAfterDidDismissSettleTheCompletedClose() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: true)
        try fixture.navigate("/book/a")
        let book = try XCTUnwrap(fixture.split.detail.topViewController as? RouteController)
        let search = fixture.search, controller = search.controller, bar = controller.searchBar
        let results = try XCTUnwrap(search.results)
        try fixture.openQuery("Fuji")
        let focusesBefore = try XCTUnwrap(fixture.count("searchFocuses"))

        // Deactivate UIKit's controller with the delegate detached so `pairedClose` stays nil while UIKit settles,
        // then deliver `willDismiss` + dismissal-deferred `setValue` + `didDismiss` + immediate clear/focus in one
        // deterministic turn before `drainSplitProjection` can run.
        controller.delegate = nil
        controller.isActive = false
        waitFor("UIKit finishes deactivating search", facts: { fixture.searchFacts }) {
            !controller.isActive && !controller.isBeingDismissed && controller.transitionCoordinator == nil
        }
        controller.delegate = search
        XCTAssertEqual(fixture.count("cancelCount"), 0)

        search.willDismissSearchController(controller)
        search.setValue("stale-from-dismiss")
        search.didDismissSearchController(controller)
        XCTAssertEqual(fixture.count("cancelCount"), 0)

        bar.text = ""
        search.searchBar(bar, textDidChange: "")
        search.searchBarTextDidBeginEditing(bar)
        controller.isActive = true
        fixture.settle("the immediate clear and reopen settle")

        XCTAssertEqual(fixture.count("cancelCount"), 1, "the finished close settled before reopening: \(fixture.searchFacts)")
        XCTAssertGreaterThan(try XCTUnwrap(fixture.count("searchFocuses")), focusesBefore,
                             "focus after didDismiss is not dropped: \(fixture.searchFacts)")
        XCTAssertEqual(bar.text, "", "a dismissal-deferred value write must not overwrite the incoming clear edit")
        XCTAssertEqual(try fixture.value(), "")
        XCTAssertEqual(fixture.count("emptyEdits"), 1)
        XCTAssertFalse(results.visible, fixture.searchFacts)
        XCTAssertTrue(fixture.split.detail.topViewController === book, fixture.searchFacts)

        // Repeat on a draft field (`draft == true`, so `input("")` does not synchronously echo `valueWritten()`):
        // settling without restoring the bar must drop the dismissal-deferred held value before `flushOwedValue()`.
        try fixture.openQuery("Fuji")
        try fixture.navigate("/draft")
        controller.delegate = nil
        controller.isActive = false
        waitFor("UIKit finishes deactivating draft search", facts: { fixture.searchFacts }) {
            !controller.isActive && !controller.isBeingDismissed && controller.transitionCoordinator == nil
        }
        controller.delegate = search
        search.willDismissSearchController(controller)
        search.setValue("stale-from-dismiss")
        search.didDismissSearchController(controller)
        bar.text = ""
        search.searchBar(bar, textDidChange: "")
        XCTAssertEqual(bar.text, "", "a dismissal-deferred value write must not overwrite a draft field's incoming clear edit")
        XCTAssertEqual(fixture.count("cancelCount"), 2)
        XCTAssertEqual(fixture.count("emptyEdits"), 2)
    }

    func testCancelButtonSupersedesUnattributedDismissalDuringOwnerMoveAndClearsResults() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: true)
        try fixture.navigate("/book/a")
        let book = try XCTUnwrap(fixture.split.detail.topViewController as? RouteController)
        let search = fixture.search, controller = search.controller, bar = controller.searchBar
        let results = try XCTUnwrap(search.results)
        try fixture.openQuery("Fuji")
        XCTAssertTrue(fixture.split.detail.topViewController === results, fixture.searchFacts)

        // UIKit reports a cover dismissal while an owner move is in flight (`mayCancelSearch == false`), then the
        // person taps the big X.
        fixture.split.searchState.beginOwnerMove()
        search.willDismissSearchController(controller)
        search.searchBarCancelButtonClicked(bar)
        fixture.settle("the explicit big-X close clears results despite the owner move")

        XCTAssertFalse(controller.isActive, fixture.searchFacts)
        XCTAssertFalse(search.open, "explicit big-X close ends the detail search session: \(fixture.searchFacts)")
        XCTAssertEqual(fixture.count("cancelCount"), 1)
        XCTAssertEqual(bar.text, "Fuji")
        XCTAssertFalse(results.visible, fixture.searchFacts)
        XCTAssertTrue(fixture.split.detail.topViewController === book, fixture.searchFacts)

        // Agent close (`closeFromAgent`) also supersedes a `.cover` dismissal during an owner move and clears results
        try fixture.openQuery("Fuji")
        XCTAssertTrue(fixture.split.detail.topViewController === results, fixture.searchFacts)
        fixture.split.searchState.beginOwnerMove()
        search.willDismissSearchController(controller)
        search.closeFromAgent()
        fixture.settle("agent close supersedes cover dismissal and clears results")
        XCTAssertFalse(controller.isActive, fixture.searchFacts)
        XCTAssertFalse(search.open, fixture.searchFacts)
        XCTAssertEqual(fixture.count("cancelCount"), 2)
        XCTAssertFalse(results.visible, fixture.searchFacts)
        XCTAssertTrue(fixture.split.detail.topViewController === book, fixture.searchFacts)
    }

    func testCancelButtonSupersedesCoverDismissalOnListLocalPairedSearch() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: false)
        let search = fixture.search, controller = search.controller, bar = controller.searchBar
        try fixture.openQuery("Fuji")

        // List-local paired search (`open == false`) keeps `isActive` across a `.cover` dismissal and lets an explicit
        // cancel button supersede `.cover` and emit `cancel`.
        fixture.split.searchState.beginOwnerMove()
        search.willDismissSearchController(controller)
        search.settlePairedClose()
        XCTAssertTrue(controller.isActive, "a cover dismissal does not force-deactivate active list-local search")
        XCTAssertEqual(fixture.count("cancelCount"), 0)

        search.searchBarCancelButtonClicked(bar)
        search.settlePairedClose()
        XCTAssertEqual(fixture.count("cancelCount"), 0, "close waits until UIKit finishes dismissal before settling")
        fixture.settle("explicit cancel button supersedes cover dismissal on list-local paired search")
        XCTAssertFalse(controller.isActive, fixture.searchFacts)
        XCTAssertEqual(fixture.count("cancelCount"), 1, fixture.searchFacts)
        XCTAssertEqual(bar.text, "Fuji")
    }

    func testCancelButtonWhenSearchIsAlreadyClosedDispatchesNoCancel() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: true)
        try fixture.navigate("/take-query")
        try fixture.openQuery("Fuji")
        let search = fixture.search, bar = search.controller.searchBar
        search.searchBarCancelButtonClicked(bar)
        fixture.settle("the first close settles")
        XCTAssertFalse(search.controller.isActive)
        XCTAssertFalse(search.open)
        XCTAssertEqual(fixture.count("cancelCount"), 1)
        XCTAssertEqual(fixture.count("emptyEdits"), 1)

        try fixture.navigate("/new-query")
        XCTAssertEqual(bar.text, "newer")
        XCTAssertEqual(try fixture.value(), "newer")

        // A tap on a lingering close button while search is already closed must neither emit cancel nor clear text
        search.searchBarCancelButtonClicked(bar)
        fixture.settle("an inactive cancel tap does nothing")
        XCTAssertEqual(fixture.count("cancelCount"), 1)
        XCTAssertEqual(fixture.count("emptyEdits"), 1)
        XCTAssertEqual(bar.text, "newer")
        XCTAssertEqual(try fixture.value(), "newer")
    }

    func testInterruptedPresentationCloseSwapsResultsAndEmitsOneBlur() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: true)
        try fixture.navigate("/book/a")
        let book = try XCTUnwrap(fixture.split.detail.topViewController as? RouteController)
        let search = fixture.search, controller = search.controller, bar = controller.searchBar
        let results = try XCTUnwrap(search.results)
        try fixture.openQuery("Fuji")
        search.searchBarCancelButtonClicked(bar)
        fixture.settle("initial close keeps Fuji")
        XCTAssertTrue(fixture.split.detail.topViewController === book, fixture.searchFacts)

        try fixture.node("search").handlers.insert("blur")
        var blurs = 0
        let previousBlur = fixture.session.presenter.onBlur
        fixture.session.presenter.onBlur = { id in
            if id == search.field?.id { blurs += 1 }
            previousBlur?(id)
        }
        defer { fixture.session.presenter.onBlur = previousBlur }

        // Drive a real presentation and cancel it while presentation holds a live transition coordinator.
        controller.isActive = true
        XCTAssertTrue(search.presenting, fixture.searchFacts)
        XCTAssertNotNil(controller.transitionCoordinator, fixture.searchFacts)
        search.searchBarCancelButtonClicked(bar)
        fixture.settle("the real mid-presentation cancel settles cleanly")
        XCTAssertFalse(controller.isActive, fixture.searchFacts)
        XCTAssertFalse(results.visible, fixture.searchFacts)
        XCTAssertTrue(fixture.split.detail.topViewController === book, fixture.searchFacts)
        XCTAssertEqual(bar.text, "Fuji")
        XCTAssertEqual(fixture.count("cancelCount"), 2)

        // Synthetic replay of the measured interrupted-presentation callback order verifying both `didPresent`'s swap
        // once presentation releases its coordinator and end-to-end single-blur semantics across UIKit's phantom
        // editing cycle during dismissal.
        blurs = 0
        search.searchBarTextDidBeginEditing(bar)
        search.willPresentSearchController(controller)
        XCTAssertTrue(search.presenting)
        XCTAssertTrue(fixture.split.detail.topViewController === results, fixture.searchFacts)

        search.searchBarCancelButtonClicked(bar)
        bar.text = ""
        search.searchBarTextDidEndEditing(bar)
        XCTAssertEqual(blurs, 1)

        // Simulate presentation skipping the initial swap (as when presentation's coordinator held N1)
        fixture.split.detail.setViewControllers([results], animated: false)
        search.didPresentSearchController(controller)
        XCTAssertTrue(fixture.split.detail.topViewController === book,
                      "didPresent swaps results out once presentation releases the coordinator: \(fixture.searchFacts)")

        // UIKit refocuses and blurs the field during dismissal; focus deduplication keeps it one blur end-to-end
        search.searchBarTextDidBeginEditing(bar)
        search.searchBarTextDidEndEditing(bar)
        XCTAssertEqual(blurs, 1, "phantom editing cycle during dismissal must not emit a duplicate blur")

        search.didDismissSearchController(controller)
        fixture.settle("the interrupted close settles")
        XCTAssertFalse(results.visible, fixture.searchFacts)
        XCTAssertTrue(fixture.split.detail.topViewController === book, fixture.searchFacts)
        XCTAssertEqual(bar.text, "Fuji")
    }

    func testClosingOrClearingResultsOverAMultiRouteDetailSwapsWithoutAnimatingPush() throws {
        guard UIApplication.shared.connectedScenes.first is UIWindowScene else { throw missing("scene", "UIKit presents search in a window scene") }
        let fixture = try boot(regular: true, detailSearch: true)
        try fixture.navigate("/book/a")
        try fixture.navigate("/push-b")
        XCTAssertEqual(fixture.split.detailRoutes.count, 2, fixture.splitFacts)
        let topDetail = try XCTUnwrap(fixture.split.detailRoutes.last)
        let results = try XCTUnwrap(fixture.search.results)
        try fixture.openQuery("Fuji")
        XCTAssertTrue(fixture.split.detail.topViewController === results, fixture.searchFacts)

        let spy = TransitionSpy()
        fixture.host.setAppDelegate(fixture.split.detail, spy)
        defer { fixture.host.setAppDelegate(fixture.split.detail, nil) }

        // Clearing the query over a two-route detail restores `[book-a, book-b]` without a push animation
        let bar = fixture.search.controller.searchBar
        bar.text = ""
        fixture.search.searchBar(bar, textDidChange: "")
        fixture.settle("clearing query restores the two-route detail")

        XCTAssertTrue(fixture.split.detail.topViewController === topDetail, fixture.searchFacts)
        XCTAssertEqual(fixture.split.detailRoutes.count, 2, fixture.searchFacts)
        XCTAssertFalse(results.visible, fixture.searchFacts)
        let restoreShow = try XCTUnwrap(spy.shows.last, "detail showed the restored route")
        XCTAssertFalse(restoreShow.animated, "hiding results over a multi-route detail must not animate as choosing a result: \(spy.shows)")

        // Choosing a result over the same two-route detail still animates a push above `HeaderSearchResults`
        try fixture.openQuery("Fuji")
        XCTAssertTrue(fixture.split.detail.topViewController === results, fixture.searchFacts)
        spy.shows.removeAll()
        try fixture.tap("result-a")
        fixture.settle("choosing a result pushes above results")
        XCTAssertTrue(fixture.split.detail.viewControllers.first === results, fixture.searchFacts)
        XCTAssertEqual(fixture.split.detail.viewControllers.count, 2, fixture.searchFacts)
        let chooseShow = try XCTUnwrap(spy.shows.last, "detail pushed the chosen result")
        XCTAssertTrue(chooseShow.animated, "choosing a result above HeaderSearchResults must still animate: \(spy.shows)")
    }
}
#endif
