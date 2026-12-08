#if !os(tvOS)
#if os(iOS)
import UIKit
#else
import AppKit
#endif
import Foundation
import ObjectiveC
import XCTest
import UserNotifications
@testable import ExactKit
@testable import ExactNotifications

private final class StubRequest: UNNotificationRequest {
    static var triggerValue: UNNotificationTrigger?
    override var trigger: UNNotificationTrigger? { Self.triggerValue }
}

private final class StubNotification: UNNotification {
    static var requestValue: UNNotificationRequest!
    override var request: UNNotificationRequest { Self.requestValue }
    override var date: Date { Date(timeIntervalSince1970: 1_800_000_000) }
}

private final class StubResponse: UNNotificationResponse {
    static var notificationValue: UNNotification!
    override var notification: UNNotification { Self.notificationValue }
    override var actionIdentifier: String { UNNotificationDefaultActionIdentifier }
}

#if os(macOS)
/// A window whose key and occlusion states are deterministic in headless
/// XCTest runs without taking macOS system focus from other sessions.
private final class QuietTestWindow: NSWindow {
    var key = false
    var occluded = false
    override var isKeyWindow: Bool { key }
    override var occlusionState: NSWindow.OcclusionState { occluded ? [] : .visible }
}
#endif

/// A remote notification's `userInfo` is its sender's payload: a push opens
/// its top-level `navigate`, as a universal link would, and nothing else of
/// the payload is read; a local notification's tap is unchanged
/// (LLP 1133.004 §9 P5).
final class NotificationOriginTests: XCTestCase {
    private var sessions: [ExactSession] = []
    #if os(iOS)
    private var windows: [UIWindow] = []
    #else
    private var windows: [NSWindow] = []
    #endif

    override func tearDown() {
        #if os(iOS)
        for window in windows { window.isHidden = true }
        #else
        for window in windows { window.close() }
        #endif
        windows = []
        for session in sessions { session.destroy() }
        sessions = []
        NotificationPresenter.shared.app = nil
        NotificationPresenter.shared.activate = nil
        NotificationPresenter.shared.quietPushWhenShown = false
        NotificationPresenter.shared.quietWaitSeconds = 1
        NotificationPresenter.shared.appActive = {
            #if os(macOS)
            NSApp.isActive
            #else
            UIApplication.shared.applicationState == .active
            #endif
        }
        super.tearDown()
    }

    /// The system's response to a tap; a push trigger has no public
    /// initializer.
    private func response(_ info: [AnyHashable: Any], push: Bool, sound: Bool = false) -> UNNotificationResponse {
        let content = UNMutableNotificationContent()
        content.userInfo = info
        if sound { content.sound = .default }
        let request = UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil)
        StubRequest.triggerValue = push ? class_createInstance(UNPushNotificationTrigger.self, 0) as? UNPushNotificationTrigger : nil
        object_setClass(request, StubRequest.self)
        StubNotification.requestValue = request
        StubResponse.notificationValue = class_createInstance(StubNotification.self, 0) as? StubNotification
        return class_createInstance(StubResponse.self, 0) as! StubResponse
    }

    private func willPresent(_ info: [AnyHashable: Any], push: Bool, sound: Bool = true, offMain: Bool = true) -> (UNNotificationPresentationOptions, Bool) {
        let center = class_createInstance(UNUserNotificationCenter.self, 0) as! UNUserNotificationCenter
        let note = response(info, push: push, sound: sound).notification
        let done = expectation(description: "willPresent")
        var result: (UNNotificationPresentationOptions, Bool) = ([], false)
        let call = {
            NotificationPresenter.shared.userNotificationCenter(center, willPresent: note) { options in
                result = (options, Thread.isMainThread)
                done.fulfill()
            }
        }
        if offMain { DispatchQueue.global().async(execute: call) } else { call() }
        wait(for: [done], timeout: 5)
        return result
    }

    #if os(iOS)
    private func makeWindowedSession(plan: Data, scene: UIWindowScene) -> (ExactSession, UIWindow) {
        let session = ExactApp.shared.makeSession(label: "quiet-\(UUID().uuidString)")
        sessions.append(session)
        let size = CGSize(width: 390, height: 844)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(origin: .zero, size: size)
        let host = UIViewController()
        window.rootViewController = host
        let view = ExactView(session: session)
        view.frame = host.view.bounds
        host.view.addSubview(view)
        window.makeKeyAndVisible()
        windows.append(window)
        XCTAssertNil(session.boot(plan: plan, size: size).error)
        return (session, window)
    }
    #else
    private func makeWindowedSession(plan: Data, at launch: String? = nil) -> (ExactSession, QuietTestWindow) {
        let session = ExactApp.shared.makeSession(label: "quiet-\(UUID().uuidString)")
        sessions.append(session)
        if let launch { XCTAssertTrue(session.openLocation(launch)) }
        let size = CGSize(width: 390, height: 844)
        _ = NSApplication.shared
        let window = QuietTestWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = ExactView(session: session)
        window.orderFront(nil)
        window.key = true
        windows.append(window)
        XCTAssertNil(session.boot(plan: plan, size: size).error)
        return (session, window)
    }
    #endif

    /// A push's tap opens in the first live session, and only that session's
    /// visit can keep a push quiet.
    private func assertTapsOpen(in session: ExactSession, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(ExactApp.shared.sessions.first(where: \.acceptsRouting) === session,
                      "a push's tap opens in the first live session", file: file, line: line)
    }

    /// A tap as the delegate receives it.
    private func tap(_ info: [AnyHashable: Any], push: Bool) {
        let center = class_createInstance(UNUserNotificationCenter.self, 0) as! UNUserNotificationCenter
        let done = expectation(description: "completion")
        NotificationPresenter.shared.userNotificationCenter(center, didReceive: response(info, push: push)) { done.fulfill() }
        wait(for: [done], timeout: 2)
    }

    /// A push's tap handed to `session`, as an embedder forwards one.
    private func push(_ info: [AnyHashable: Any], to session: ExactSession) {
        ExactApp.shared.openNotification(response(info, push: true), session: session)
    }

    /// Three forged entries for a live session: the module's activation
    /// entry, an older build's top-level shape from another process, and
    /// that shape with an empty `navigate` naming a module event.
    private func forgeries(_ session: ExactSession) -> [[AnyHashable: Any]] {
        [["exact": ["navigate": "/forged", "session": session.label, "owner": session.notificationOwnerID,
                    "process": ExactApp.shared.notificationProcessID]],
         ["navigate": "/forged", "session": session.label, "owner": "x", "process": "another"],
         ["navigate": "", "session": session.label, "owner": "x", "process": "another",
          "extension": "notifications", "event": "notificationclick", "args": "[\"t\",{}]"]]
    }

    private func session() -> (ExactSession, () -> Int) {
        let session = ExactApp.shared.makeSession(label: "origin-\(UUID().uuidString)")
        sessions.append(session)
        NotificationPresenter.shared.app = ExactApp.shared
        var activations = 0
        NotificationPresenter.shared.activate = { if $0 === session { activations += 1 } }
        return (session, { activations })
    }

    func testOnlyAPresentedLocalPostRaisesShow() throws {
        let (session, activations) = session()
        let args = #"["lab",{"tag":"lab","title":"Reminder","body":null,"data":null,"action":"discard","reply":"discard"}]"#
        let info = ["exact": ["session": session.label, "owner": session.notificationOwnerID,
                              "extension": "notifications", "event": "notificationclick", "args": args, "navigate": "/lab"]]
        let presenter = NotificationPresenter.shared
        let push = response(info, push: true).notification
        XCTAssertTrue(push.request.trigger is UNPushNotificationTrigger)
        let center = class_createInstance(UNUserNotificationCenter.self, 0) as! UNUserNotificationCenter
        let pushed = expectation(description: "push completion on the delegate queue")
        DispatchQueue.global().async {
            presenter.userNotificationCenter(center, willPresent: push) { options in
                XCTAssertFalse(Thread.isMainThread)
                XCTAssertTrue(options.contains(.banner))
                pushed.fulfill()
            }
        }
        wait(for: [pushed], timeout: 5)
        let unrelated = response([:], push: false).notification
        let returned = expectation(description: "unrelated local post completes on the delegate queue")
        DispatchQueue.global().async {
            presenter.userNotificationCenter(center, willPresent: unrelated) { _ in
                XCTAssertFalse(Thread.isMainThread)
                returned.fulfill()
            }
        }
        wait(for: [returned], timeout: 5)
        let local = response(info, push: false).notification
        ExactApp.shared.presentNotification(local, options: []) { XCTAssertTrue($0.isEmpty) }
        ExactApp.shared.presentNotification(local, options: [.sound, .badge]) { XCTAssertEqual($0, [.sound, .badge]) }
        XCTAssertTrue(session.heldModuleEvents.isEmpty)
        let shown = expectation(description: "local presentation and visibility on main")
        DispatchQueue.global().async {
            presenter.userNotificationCenter(center, willPresent: local) { options in
                XCTAssertTrue(Thread.isMainThread)
                XCTAssertTrue(options.contains(.banner))
                shown.fulfill()
            }
        }
        wait(for: [shown], timeout: 5)
        let held = try XCTUnwrap(session.heldModuleEvents.first)
        let event = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(held.utf8)) as? [String: Any])
        XCTAssertEqual(event["event"] as? String, "notificationshow")
        XCTAssertEqual(event["activation"] as? Bool, false)
        XCTAssertEqual((event["args"] as? [Any])?.first as? String, "lab")
        let payload = try XCTUnwrap((event["args"] as? [Any])?.last as? [String: Any])
        XCTAssertEqual(Set(payload.keys), ["tag", "title", "body", "data"])
        XCTAssertEqual(session.heldModuleEvents.count, 1)
        let old = response(["session": session.label, "owner": session.notificationOwnerID, "navigate": "/old"], push: false)
        ExactApp.shared.presentNotification(old.notification, options: [.banner]) { XCTAssertEqual($0, [.banner]) }
        XCTAssertEqual(session.heldModuleEvents.count, 2)
        XCTAssertNil(session.launchLocation)
        XCTAssertEqual(activations(), 0)
    }

    func testAForgedPushOpensOnlyItsTopLevelNavigate() {
        for (index, opened) in [nil, "/forged", nil].enumerated() {
            let (session, activations) = self.session()
            let forged = forgeries(session)[index]
            push(forged, to: session)
            XCTAssertEqual(session.launchLocation, opened, "\(forged)")
            XCTAssertTrue(session.pendingLaunchLocations.isEmpty, "\(forged)")
            XCTAssertTrue(session.heldModuleEvents.isEmpty, "\(forged)")
            XCTAssertEqual(activations(), opened == nil ? 0 : 1, "\(forged)")
        }
    }

    func testAPushWithoutAStringLocationOpensNothing() {
        for info: [AnyHashable: Any] in [[:], ["navigate": 42], ["navigate": ["/a"]], ["navigate": ""], ["navigate": " \n"],
                                         ["aps": ["alert": "hi"], "url": "/thread/1"]] {
            let (session, activations) = self.session()
            push(info, to: session)
            XCTAssertNil(session.launchLocation, "\(info)")
            XCTAssertTrue(session.heldModuleEvents.isEmpty, "\(info)")
            XCTAssertEqual(activations(), 0, "\(info)")
        }
    }

    /// The Expo push service sends a message's `data` as the payload's `body`
    /// object, beside keys of its own: a push opens that object's `navigate`,
    /// and a top-level `navigate` comes first. Another sender's `body` is not
    /// read.
    func testAPushFromTheExpoPushServiceOpensItsBodysNavigate() {
        let expo: [AnyHashable: Any] = ["aps": ["alert": ["title": "Deploy", "body": "Finished in 2 minutes"]],
                                        "experienceId": "@owner/app", "scopeKey": "@owner/app", "projectId": "p",
                                        "body": ["workflowRunId": "7", "navigate": "/workflows/7"]]
        var both = expo
        both["navigate"] = "/top"
        for (info, opened) in [(expo, "/workflows/7"), (both, "/top"),
                               (["scopeKey": "@owner/app", "body": ["navigate": 42]] as [AnyHashable: Any], nil),
                               (["scopeKey": "@owner/app", "body": "/workflows/7"] as [AnyHashable: Any], nil),
                               (["scopeKey": "@owner/app", "body": ["workflowRunId": "7"]] as [AnyHashable: Any], nil),
                               (["body": ["navigate": "/workflows/7"]] as [AnyHashable: Any], nil)] {
            let (session, activations) = self.session()
            push(info, to: session)
            XCTAssertEqual(session.launchLocation, opened, "\(info)")
            XCTAssertTrue(session.heldModuleEvents.isEmpty, "\(info)")
            XCTAssertEqual(activations(), opened == nil ? 0 : 1, "\(info)")
        }
    }

    /// A push's location is reduced as a local notification's is
    /// (`openLocation`, the router's `location_of`): whatever its scheme or
    /// origin, it is a location of the app's own. The app's own link handlers
    /// are not a push's to choose: a server never picks what a handler's
    /// template loads, and an HTML file is never opened as a page.
    func testAPushsLocationIsReducedAsALocalNotificationsIs() throws {
        let page = FileManager.default.temporaryDirectory.appendingPathComponent("push-\(UUID().uuidString).html")
        try Data("<p>hi</p>".utf8).write(to: page)
        defer { try? FileManager.default.removeItem(at: page) }
        let cases: [(String, String?)] = [("/thread/7?x=1", "/thread/7?x=1"),
                                          ("https://elsewhere.example/thread/9", "/thread/9"),
                                          ("javascript:alert(1)", "/alert(1)"),
                                          ("exacttest://thread/7", "/thread/7"),
                                          ("https://attacker.example/phish", "/phish"),
                                          (page.absoluteString, nil)]
        for (navigate, location) in cases {
            let (session, _) = self.session()
            session.protocolHandlers = [["protocol": "exacttest", "url": "/open?u=%s"], ["protocol": "https", "url": "/browse?u=%s"]]
            push(["navigate": navigate], to: session)
            let reduced = session.runtime.location(of: navigate)
            XCTAssertEqual(session.launchLocation, location ?? reduced, navigate)
            XCTAssertEqual(session.launchLocation, reduced, "the router's location_of: \(navigate)")
            XCTAssertFalse(session.launchLocation?.hasPrefix("/open?") == true || session.launchLocation?.hasPrefix("/browse?") == true,
                           "no handler's template: \(navigate)")
        }
    }

    /// An embedder's chosen session is never swapped for another: a tap for
    /// a session that is gone opens nothing anywhere.
    func testAPushForASessionThatIsGoneOpensNothing() {
        let (gone, _) = self.session()
        let (other, activations) = self.session()
        gone.destroy()
        push(["navigate": "/account-a"], to: gone)
        XCTAssertNil(other.launchLocation)
        XCTAssertTrue(other.pendingLaunchLocations.isEmpty)
        XCTAssertEqual(activations(), 0)
    }

    func testAPushGoesToTheSessionNamedElseTheFirstLiveOne() {
        let (first, _) = self.session()
        let (named, _) = self.session()
        push(["navigate": "/named"], to: named)
        XCTAssertEqual(named.launchLocation, "/named")
        XCTAssertNil(first.launchLocation)
        let live = ExactApp.shared.sessions.first { $0.state != .destroyed }
        let before = live?.launchLocation
        tap(["navigate": "/default"], push: true)
        XCTAssertNotNil(live)
        if before == nil { XCTAssertEqual(live?.launchLocation, "/default") }
        else { XCTAssertEqual(live?.pendingLaunchLocations.last, "/default") }
    }

    /// An embedder forwards from its own delegate, whose callbacks may come
    /// on any thread: the tap is delivered on the main thread, once.
    func testAPushForwardedOffTheMainThreadIsDeliveredOnItOnce() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_NAVIGATION_BARS_PLAN"], "build.mjs --test compiles the fixture's plan")
        let session = ExactApp.shared.makeSession(label: "origin-\(UUID().uuidString)")
        sessions.append(session)
        XCTAssertNil(session.boot(plan: try Data(contentsOf: URL(fileURLWithPath: path)), size: CGSize(width: 390, height: 844)).error)
        NotificationPresenter.shared.app = ExactApp.shared
        var threads: [Bool] = []
        NotificationPresenter.shared.activate = { if $0 === session { threads.append(Thread.isMainThread) } }
        let tapped = response(["navigate": "/plain"], push: true)
        let forwarded = expectation(description: "forwarded twice from a background queue")
        forwarded.expectedFulfillmentCount = 2
        for _ in 0..<2 {
            DispatchQueue.global().async {
                ExactApp.shared.openNotification(tapped, session: session)
                forwarded.fulfill()
            }
        }
        wait(for: [forwarded], timeout: 5)
        let deadline = Date().addingTimeInterval(5)
        while threads.isEmpty, Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.02)) }
        RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        XCTAssertEqual(threads, [true], "delivered once, on the main thread")
        let tree = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(session.agent("{\"op\":\"tree\"}").utf8)) as? [String: Any])
        let ids = (tree["nodes"] as? [[String: Any]] ?? []).compactMap { ($0["props"] as? [String: Any])?["testId"] as? String }
        XCTAssertTrue(ids.contains("route-plain"), "\(ids)")
    }

    func testOneTapIsOpenedOnce() {
        let (session, _) = self.session()
        let tapped = response(["navigate": "/once"], push: true)
        ExactApp.shared.openNotification(tapped, session: session)
        ExactApp.shared.openNotification(tapped, session: session)
        XCTAssertEqual(session.launchLocation, "/once")
        XCTAssertTrue(session.pendingLaunchLocations.isEmpty)
    }

    func testALocalNotificationsTapIsUnchanged() {
        var (session, activations) = self.session()
        tap(forgeries(session)[0], push: false)
        XCTAssertEqual(session.launchLocation, "/forged")
        XCTAssertEqual(activations(), 1)
        (session, activations) = self.session()
        tap(forgeries(session)[1], push: false)
        XCTAssertEqual(session.launchLocation, "/forged")
        (session, activations) = self.session()
        tap(forgeries(session)[2], push: false)
        XCTAssertNil(session.launchLocation)
        XCTAssertEqual(session.heldModuleEvents.count, 1)
        XCTAssertEqual(activations(), 1)
    }

    /// With `quiet_push_when_shown`, a push that arrives in front is not
    /// presented (no banner, sound or list entry) when its tap would open the
    /// visit the focused window shows as it is; any other push, and any local
    /// notification, is presented (LLP 1133.004 §9 P5).
    func testQuietPushWhenShownSuppressesMatchingFocusedRouteOnly() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_NAVIGATION_BARS_PLAN"], "build.mjs --test compiles the fixture's plan")
        let plan = try Data(contentsOf: URL(fileURLWithPath: path))
        #if os(iOS)
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "a window's foreground focus is read from its UIWindowScene")
        }
        let (session, window) = makeWindowedSession(plan: plan, scene: scene)
        #else
        let (session, window) = makeWindowedSession(plan: plan)
        #endif
        NotificationPresenter.shared.app = ExactApp.shared
        NotificationPresenter.shared.appActive = { true }
        assertTapsOpen(in: session)
        XCTAssertTrue(session.navigate("/plain?tab=1#sec-1"))
        XCTAssertEqual(session.location, "/plain?tab=1#sec-1")

        // Opt-in off (default): even a matching push presents with banner, list and sound on the delegate queue.
        NotificationPresenter.shared.quietPushWhenShown = false
        let (defaultOpts, defaultOnMain) = willPresent(["navigate": "/plain?tab=1"], push: true)
        XCTAssertEqual(defaultOpts, [.banner, .list, .sound])
        XCTAssertFalse(defaultOnMain)

        // Opt-in on: matching canonical path + query (ignoring fragment, scheme/origin, forged _exact_share, and Expo body.navigate) is quiet.
        NotificationPresenter.shared.quietPushWhenShown = true
        let quietPayloads: [[AnyHashable: Any]] = [
            ["navigate": "/plain?tab=1"],
            ["navigate": "/plain?tab=1#other"],
            ["navigate": "plain?tab=1"],
            ["navigate": "/a/../plain?tab=1"],
            ["navigate": "https://chat.example/plain?tab=1#bottom"],
            ["navigate": "chat://plain?tab=1"],
            ["navigate": "/plain?tab=1&_exact_share=forged"],
            ["experienceId": "@owner/app", "body": ["navigate": "/plain?tab=1"]],
            ["scopeKey": "@owner/app", "body": ["navigate": "/plain?tab=1#msg"]],
        ]
        for payload in quietPayloads {
            let (opts, onMain) = willPresent(payload, push: true)
            XCTAssertTrue(opts.isEmpty, "expected quiet for \(payload), got \(opts)")
            XCTAssertTrue(onMain)
        }

        // Non-matching path, query, missing navigate, or non-Expo body still present.
        let loudPayloads: [[AnyHashable: Any]] = [
            ["navigate": "/detail"],
            ["navigate": "/plain"],
            ["navigate": "/plain?tab=2"],
            ["navigate": "/plain/?tab=1"],
            ["aps": ["alert": "hi"]],
            ["navigate": "   "],
            ["body": ["navigate": "/plain?tab=1"]],
            ["scopeKey": "@owner/app", "navigate": "/detail", "body": ["navigate": "/plain?tab=1"]],
        ]
        for payload in loudPayloads {
            let (opts, _) = willPresent(payload, push: true)
            XCTAssertEqual(opts, [.banner, .list, .sound], "expected presentation for \(payload)")
        }

        // Local notifications are never suppressed by quiet_push_when_shown.
        let localInfo: [AnyHashable: Any] = ["session": session.label, "owner": session.notificationOwnerID, "navigate": "/plain?tab=1"]
        let (localOpts, _) = willPresent(localInfo, push: false)
        XCTAssertEqual(localOpts, [.banner, .list, .sound])

        // Embedder forwarding through ExactApp.presentNotification preserves its final options,
        // including `[.badge]` or banners, even for a matching push (LLP 1133.004 §9 P5).
        for finalOptions: UNNotificationPresentationOptions in [[.badge], [.banner, .list, .sound]] {
            let forwarded = expectation(description: "forwarded push preserves \(finalOptions)")
            ExactApp.shared.presentNotification(response(["navigate": "/plain?tab=1"], push: true, sound: true).notification,
                                                options: finalOptions) { opts in
                XCTAssertEqual(opts, finalOptions)
                forwarded.fulfill()
            }
            wait(for: [forwarded], timeout: 5)
        }

        // A window or a view drawn at zero opacity shows nothing, though the window stays key
        // (`setWindowOpacity(0)` on the Mac).
        #if os(macOS)
        let fades: [(CGFloat) -> Void] = [{ window.alphaValue = $0 }, { window.contentView?.alphaValue = $0 }]
        #else
        let fades: [(CGFloat) -> Void] = [{ window.alpha = $0 }, { window.rootViewController?.view.alpha = $0 }]
        #endif
        for fade in fades {
            fade(0)
            XCTAssertEqual(willPresent(["navigate": "/plain?tab=1"], push: true).0, [.banner, .list, .sound])
            fade(1)
            XCTAssertTrue(willPresent(["navigate": "/plain?tab=1"], push: true).0.isEmpty)
        }
        #if os(macOS)
        // An opaque floating panel can cover the whole window, which stays key and visible.
        window.occluded = true
        XCTAssertEqual(willPresent(["navigate": "/plain?tab=1"], push: true).0, [.banner, .list, .sound])
        window.occluded = false
        XCTAssertTrue(willPresent(["navigate": "/plain?tab=1"], push: true).0.isEmpty)
        #else
        // An embedder's controller presented full screen over the page covers it, though UIKit keeps the page in
        // the key window.
        let cover = UIViewController()
        cover.modalPresentationStyle = .overFullScreen
        cover.view.backgroundColor = .systemBackground
        window.rootViewController?.present(cover, animated: false)
        XCTAssertEqual(willPresent(["navigate": "/plain?tab=1"], push: true).0, [.banner, .list, .sound])
        cover.dismiss(animated: false)
        waitFor("the cover dismissed") { window.rootViewController?.presentedViewController == nil }
        XCTAssertTrue(willPresent(["navigate": "/plain?tab=1"], push: true).0.isEmpty)
        #endif

        // The owner reads `navigate` behind the work queued before it, and a push waits no longer
        // than `quietWaitSeconds` for it: a stalled owner holds no notification, nor more than
        // `quietReadingLimit` readings, and a reading that lands late answers nothing more.
        let presenter = NotificationPresenter.shared
        let center = class_createInstance(UNUserNotificationCenter.self, 0) as! UNUserNotificationCenter
        presenter.quietWaitSeconds = 0.05
        let stalled = DispatchSemaphore(value: 0)
        Owner.shared.post { stalled.wait() }
        // Released in any case, so a main-thread call that waits on the owner meanwhile cannot hang the run.
        DispatchQueue.global().asyncAfter(deadline: .now() + 10) { stalled.signal() }
        let pushes = NotificationPresenter.quietReadingLimit + 2
        let answers = DispatchSemaphore(value: 0)
        let lock = NSLock()
        var stalledOptions: [UNNotificationPresentationOptions] = []
        for _ in 0..<pushes {
            let note = response(["navigate": "/plain?tab=1"], push: true, sound: true).notification
            presenter.userNotificationCenter(center, willPresent: note) { options in
                lock.withLock { stalledOptions.append(options) }
                answers.signal()
            }
        }
        XCTAssertEqual(presenter.quietReadings, NotificationPresenter.quietReadingLimit)
        for _ in 0..<pushes {
            XCTAssertEqual(answers.wait(timeout: .now() + 5), .success, "answered while the owner stalls")
        }
        stalled.signal()
        Owner.shared.sync {}
        waitForMainQueue("the late readings")
        XCTAssertEqual(presenter.quietReadings, 0)
        XCTAssertEqual(answers.wait(timeout: .now()), .timedOut, "each push answered once")
        XCTAssertEqual(lock.withLock { stalledOptions }, Array(repeating: [.banner, .list, .sound], count: pushes))
        presenter.quietWaitSeconds = 1
        XCTAssertTrue(willPresent(["navigate": "/plain?tab=1"], push: true).0.isEmpty)

        // The wait starts when the push arrives and ends off the main thread: a main thread busy for longer holds
        // no notification either, and a push answered meanwhile is not read once the main thread is free.
        presenter.quietWaitSeconds = 0
        let busy = response(["navigate": "/plain?tab=1"], push: true, sound: true).notification
        let answered = DispatchSemaphore(value: 0), queued = DispatchSemaphore(value: 0)
        var busyOptions: UNNotificationPresentationOptions?
        DispatchQueue.global().async {
            presenter.userNotificationCenter(center, willPresent: busy) { options in
                busyOptions = options
                answered.signal()
            }
            queued.signal()
        }
        XCTAssertEqual(answered.wait(timeout: .now() + 5), .success, "answered while the main thread waits")
        XCTAssertEqual(queued.wait(timeout: .now() + 5), .success)
        XCTAssertEqual(busyOptions, [.banner, .list, .sound])
        waitForMainQueue("the main thread's turn at the push")
        XCTAssertEqual(presenter.quietReadings, 0, "an answered push is not read")
        Owner.shared.sync {}
        waitForMainQueue()
        XCTAssertEqual(answered.wait(timeout: .now()), .timedOut, "answered once")
        presenter.quietWaitSeconds = 1

        // Modal route over /plain changes the shown route to /sheet: /plain presents, /sheet is quiet.
        XCTAssertTrue(session.navigate("/sheet"))
        XCTAssertEqual(willPresent(["navigate": "/plain?tab=1"], push: true).0, [.banner, .list, .sound])
        XCTAssertTrue(willPresent(["navigate": "/sheet"], push: true).0.isEmpty)

        // The visit the presenter applied last decides, not one the runtime has
        // committed whose batch the presenter has not applied yet.
        let unapplied = session.runtime.hostGo("/detail", now: session.now())
        let committed = unapplied.ops.first { $0.op == .router && $0.payload["top"] != nil }
        XCTAssertEqual(committed?.payload["url"] as? String, "/detail")
        XCTAssertEqual(committed?.payload["external"] as? Bool, true)
        XCTAssertTrue(willPresent(["navigate": "/sheet"], push: true).0.isEmpty)
        XCTAssertEqual(willPresent(["navigate": "/detail"], push: true).0, [.banner, .list, .sound])
    }

    /// A view that a container above it clips away, such as an embedded view
    /// scrolled out of its scroller, or one an embedder paints over without
    /// presenting a controller, shows nothing in its key window, and its
    /// visit quiets no push (LLP 1133.004 §9 P5).
    func testQuietPushPresentsOverAViewClippedAwayOrPaintedOver() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_NAVIGATION_BARS_PLAN"], "build.mjs --test compiles the fixture's plan")
        let plan = try Data(contentsOf: URL(fileURLWithPath: path))
        let size = CGSize(width: 390, height: 844), half = CGRect(x: 0, y: 0, width: 390, height: 422)
        let session = ExactApp.shared.makeSession(label: "quiet-clipped-\(UUID().uuidString)")
        sessions.append(session)
        let view = ExactView(session: session)
        view.frame = half
        #if os(iOS)
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "a window's foreground focus is read from its UIWindowScene")
        }
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(origin: .zero, size: size)
        let host = UIViewController()
        window.rootViewController = host
        let scroller = UIView(frame: half)
        host.view.addSubview(scroller)
        window.makeKeyAndVisible()
        #else
        _ = NSApplication.shared
        let window = QuietTestWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let scroller = NSView(frame: half)
        window.contentView?.addSubview(scroller)
        window.orderFront(nil)
        window.key = true
        #endif
        windows.append(window)
        scroller.clipsToBounds = true
        scroller.addSubview(view)
        XCTAssertNil(session.boot(plan: plan, size: half.size).error)
        XCTAssertTrue(session.navigate("/plain"))
        assertTapsOpen(in: session)
        NotificationPresenter.shared.app = ExactApp.shared
        NotificationPresenter.shared.quietPushWhenShown = true
        NotificationPresenter.shared.appActive = { true }
        XCTAssertTrue(willPresent(["navigate": "/plain"], push: true).0.isEmpty)

        // A view the embedder lays over the scroller paints over the page where its background fills all of it;
        // a clear one, or one that leaves part of the page out, covers nothing. One inside a clear view covers too.
        #if os(iOS)
        let content: UIView = try XCTUnwrap(window.rootViewController?.view)
        let over = UIView(frame: half), inside = UIView(frame: half)
        let paint: (UIView, Bool) -> Void = { $0.backgroundColor = $1 ? .systemBackground : nil }
        #else
        let content: NSView = try XCTUnwrap(window.contentView)
        let over = NSView(frame: half), inside = NSView(frame: half)
        let paint: (NSView, Bool) -> Void = {
            $0.wantsLayer = true
            $0.layer?.backgroundColor = $1 ? NSColor.windowBackgroundColor.cgColor : nil
        }
        #endif
        content.addSubview(over)
        XCTAssertTrue(willPresent(["navigate": "/plain"], push: true).0.isEmpty, "a clear view covers nothing")
        paint(over, true)
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
        over.frame.size.height = half.height / 2
        XCTAssertTrue(willPresent(["navigate": "/plain"], push: true).0.isEmpty, "part of the page shows")
        over.frame = half
        paint(over, false)
        over.addSubview(inside)
        paint(inside, true)
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
        over.isHidden = true
        XCTAssertTrue(willPresent(["navigate": "/plain"], push: true).0.isEmpty)
        over.removeFromSuperview()

        // Moved past the scroller's end, the view is inside the window but clipped away.
        view.frame.origin.y = half.height
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
    }

    /// Quiet push reads only the focused window while the app is active in front,
    /// and only when that window holds the session the push's tap opens in, the
    /// first live one: an unfocused window's route, another session's, a
    /// headless session, an inactive Mac app or a backgrounded iOS app never
    /// suppresses a push (LLP 1133.004 §9 P5).
    func testQuietPushReadsOnlyTheFocusedActiveWindow() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_NAVIGATION_BARS_PLAN"], "build.mjs --test compiles the fixture's plan")
        let plan = try Data(contentsOf: URL(fileURLWithPath: path))
        #if os(iOS)
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "a window's foreground focus is read from its UIWindowScene")
        }
        let (first, firstWindow) = makeWindowedSession(plan: plan, scene: scene)
        let (second, secondWindow) = makeWindowedSession(plan: plan, scene: scene)
        #else
        let (first, firstWindow) = makeWindowedSession(plan: plan)
        let (second, secondWindow) = makeWindowedSession(plan: plan)
        #endif
        // A headless (unmounted) session showing /plain must not suppress a push either.
        let headless = ExactApp.shared.makeSession(label: "quiet-headless-\(UUID().uuidString)")
        sessions.append(headless)
        XCTAssertNil(headless.boot(plan: plan, size: CGSize(width: 390, height: 844)).error)
        XCTAssertTrue(headless.navigate("/plain"))

        NotificationPresenter.shared.app = ExactApp.shared
        NotificationPresenter.shared.quietPushWhenShown = true
        NotificationPresenter.shared.appActive = { true }
        XCTAssertTrue(first.navigate("/plain"))
        XCTAssertTrue(second.navigate("/detail"))
        assertTapsOpen(in: first)

        // The first window is focused: /plain is quiet, /detail (in the unfocused second) presents.
        #if os(iOS)
        firstWindow.makeKeyAndVisible()
        #else
        secondWindow.key = false
        firstWindow.key = true
        #endif
        XCTAssertTrue(willPresent(["navigate": "/plain"], push: true).0.isEmpty)
        XCTAssertEqual(willPresent(["navigate": "/detail"], push: true).0, [.banner, .list, .sound])

        // With the second window focused, a tap would open /detail in the first: nothing is quiet.
        #if os(iOS)
        secondWindow.makeKeyAndVisible()
        #else
        firstWindow.key = false
        secondWindow.key = true
        #endif
        XCTAssertEqual(willPresent(["navigate": "/detail"], push: true).0, [.banner, .list, .sound])
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
        #if os(iOS)
        firstWindow.makeKeyAndVisible()
        #else
        secondWindow.key = false
        firstWindow.key = true
        #endif

        // App inactive (macOS/iOS) or backgrounded (iOS): even the focused window's route presents.
        NotificationPresenter.shared.appActive = { false }
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
        NotificationPresenter.shared.appActive = { true }
        #if os(iOS)
        AppBackground.heard(UIApplication.didEnterBackgroundNotification)
        defer {
            AppBackground.heard(UIApplication.willEnterForegroundNotification)
            AppBackground.invalidate()
        }
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
        #endif
    }

    /// A window that holds two sessions, as the sample host's two panes do,
    /// shows two locations, and a push for either is presented (LLP 1133.004
    /// §9 P5).
    func testQuietPushPresentsWhenFocusedWindowContainsMultipleSessions() throws {
        let path = try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_NAVIGATION_BARS_PLAN"], "build.mjs --test compiles the fixture's plan")
        let plan = try Data(contentsOf: URL(fileURLWithPath: path))
        let size = CGSize(width: 390, height: 844)
        let left = ExactApp.shared.makeSession(label: "quiet-left-\(UUID().uuidString)")
        let right = ExactApp.shared.makeSession(label: "quiet-right-\(UUID().uuidString)")
        sessions.append(contentsOf: [left, right])
        #if os(iOS)
        guard let scene = hostedWindowScene() else {
            throw missing("scene", "a window's foreground focus is read from its UIWindowScene")
        }
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(origin: .zero, size: size)
        let host = UIViewController()
        window.rootViewController = host
        let leftPane = UIView(frame: CGRect(x: 0, y: 0, width: size.width / 2, height: size.height))
        let leftView = ExactView(session: left)
        leftView.frame = leftPane.bounds
        leftPane.addSubview(leftView)
        let rightView = ExactView(session: right)
        rightView.frame = CGRect(x: size.width / 2, y: 0, width: size.width / 2, height: size.height)
        host.view.addSubview(leftPane)
        host.view.addSubview(rightView)
        window.makeKeyAndVisible()
        windows.append(window)
        #else
        _ = NSApplication.shared
        let window = QuietTestWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let container = NSView(frame: NSRect(origin: .zero, size: size))
        let leftPane = NSView(frame: NSRect(x: 0, y: 0, width: size.width / 2, height: size.height))
        let leftView = ExactView(session: left)
        leftView.frame = leftPane.bounds
        leftPane.addSubview(leftView)
        let rightView = ExactView(session: right)
        rightView.frame = NSRect(x: size.width / 2, y: 0, width: size.width / 2, height: size.height)
        container.addSubview(leftPane)
        container.addSubview(rightView)
        window.contentView = container
        window.orderFront(nil)
        window.key = true
        windows.append(window)
        #endif
        XCTAssertNil(left.boot(plan: plan, size: CGSize(width: size.width / 2, height: size.height)).error)
        XCTAssertNil(right.boot(plan: plan, size: CGSize(width: size.width / 2, height: size.height)).error)
        XCTAssertTrue(left.navigate("/plain"))
        XCTAssertTrue(right.navigate("/detail"))

        NotificationPresenter.shared.app = ExactApp.shared
        NotificationPresenter.shared.quietPushWhenShown = true
        NotificationPresenter.shared.appActive = { true }

        // Neither pane's route is silenced while both sessions share the focused window.
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
        XCTAssertEqual(willPresent(["navigate": "/detail"], push: true).0, [.banner, .list, .sound])

        // Hiding the pane that holds the left session, not its view, leaves right the one session shown there; a
        // push's tap opens in left, the first live session, so nothing is quiet.
        assertTapsOpen(in: left)
        leftPane.isHidden = true
        XCTAssertEqual(willPresent(["navigate": "/plain"], push: true).0, [.banner, .list, .sound])
        XCTAssertEqual(willPresent(["navigate": "/detail"], push: true).0, [.banner, .list, .sound])

        // Hiding right's view leaves left, where the tap opens, the one session shown.
        leftPane.isHidden = false
        rightView.isHidden = true
        XCTAssertTrue(willPresent(["navigate": "/plain"], push: true).0.isEmpty)
        XCTAssertEqual(willPresent(["navigate": "/detail"], push: true).0, [.banner, .list, .sound])
    }

    #if os(macOS)
    private func compile(_ source: String) throws -> Data {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        try source.write(to: dir.appendingPathComponent("app.contract"), atomically: true, encoding: .utf8)
        let compiler = Process()
        compiler.executableURL = URL(fileURLWithPath: try XCTUnwrap(ProcessInfo.processInfo.environment["EXACT_CONTRACT"], "build.mjs --test builds the Contract compiler and names it"))
        compiler.arguments = ["build", dir.appendingPathComponent("app.contract").path, "-o", dir.appendingPathComponent("app.plan").path]
        try compiler.run(); compiler.waitUntilExit()
        XCTAssertEqual(compiler.terminationStatus, 0)
        return try Data(contentsOf: dir.appendingPathComponent("app.plan"))
    }

    /// A location only `notfound` takes is no declared route's. With no
    /// navigation root its tap is refused, and its push is presented over it;
    /// a root's `navigate` opens it again, and its push is quiet (LLP
    /// 1133.004 §9 P5).
    func testQuietPushOverANotFoundVisitFollowsWhereItsTapGoes() throws {
        let routes = "routes nav\n  home \"/\"\n  chat \"/conversations/:id\"\n  notfound\n"
        NotificationPresenter.shared.app = ExactApp.shared
        NotificationPresenter.shared.quietPushWhenShown = true
        NotificationPresenter.shared.appActive = { true }

        let plain = try compile(routes + "component App\n  view\n    main\n      text top(nav).url\n")
        let (session, window) = makeWindowedSession(plan: plain, at: "/missing")
        XCTAssertEqual(session.location, "/missing")
        XCTAssertEqual(willPresent(["navigate": "/missing"], push: true).0, [.banner, .list, .sound])
        XCTAssertFalse(session.openLocation("/missing"), "the tap is refused")
        XCTAssertTrue(session.openLocation("/conversations/c1"))
        XCTAssertEqual(session.location, "/conversations/c1")
        XCTAssertTrue(willPresent(["navigate": "/conversations/c1"], push: true).0.isEmpty)
        window.key = false

        let rooted = try compile(routes + "component App\n  action follow(url: string)\n    nav = go(nav, url)\n  view\n"
            + "    main navigationKey=`${top(nav).id}` navigationBack=\"back\" navigate=follow\n      text top(nav).url\n")
        let (root, _) = makeWindowedSession(plan: rooted)
        XCTAssertTrue(root.openLocation("/missing"))
        XCTAssertEqual(root.location, "/missing")
        // A push's tap opens in the first live session, which refuses /missing: it is presented over the rooted one.
        XCTAssertEqual(willPresent(["navigate": "/missing"], push: true).0, [.banner, .list, .sound])
        // With that session gone, the tap opens in the rooted one, whose `navigate` takes /missing.
        session.destroy()
        assertTapsOpen(in: root)
        XCTAssertTrue(willPresent(["navigate": "/missing"], push: true).0.isEmpty)
        XCTAssertEqual(willPresent(["navigate": "/conversations/c1"], push: true).0, [.banner, .list, .sound])
    }
    #endif
}
#endif
