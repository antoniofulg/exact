#if os(macOS)
import AppKit
#else
import UIKit
#endif
import XCTest
import CryptoKit
import ImageIO
@testable import ExactKit
@testable import ExactPickers
@testable import ExactSurfaces

private let recoveryReply = UnsafeMutablePointer<UInt8>.allocate(capacity: 128)
private var recoveryLength: UInt32 = 0
private var replacementLost = true
private var replacements = 0
var controlEvents: [[String: Any]] = []
private var onControlEvent: ((UInt32, [String: Any]) -> Void)?
private var controlInputStatus: UInt32 = 0
private var boundObjects: [NSDictionary] = []
private var boundJSON: [Data] = []
private var motionPreferences: [Bool] = []
private var storagePaths: [[String]] = []
private var storageAtBind: [Int] = []
private let storageSnapshot = Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGMQMgn7DwAClAGcHVtGXwAAAABJRU5ErkJggg==")!
final class SurfaceControlTests: XCTestCase {
    func testCanvasReceivesItsSessionsStorageBeforeBindingAndOnlyOnce() throws {
        storagePaths = []
        var shared: GpuModule?
        for store in ["first", "second"] {
            let (session, canvas, _) = fixture()
            defer { session.destroy() }
            let module = try XCTUnwrap(shared ?? session.surfaceHost.modules[""])
            shared = module
            let root = FileManager.default.temporaryDirectory.appendingPathComponent("gpu-storage-\(UUID().uuidString)-\(store)")
            defer { try? FileManager.default.removeItem(at: root) }
            session.appFileRoots = ["data": root.path + "/data", "cache": root.path + "/cache", "tmp": root.path + "/temporary"]
            module.storage = { _, d, dl, c, cl, t, tl in
                let paths = [(d, dl), (c, cl), (t, tl)].map { String(decoding: UnsafeBufferPointer(start: $0.0, count: $0.1), as: UTF8.self) }
                storagePaths.append(paths)
                do {
                    try FileManager.default.createDirectory(atPath: paths[1], withIntermediateDirectories: true)
                    try storageSnapshot.write(to: URL(fileURLWithPath: paths[1] + "/snapshot.png"))
                    return true
                } catch { return false }
            }
            session.surfaceHost.destroy(view: canvas.id)
            session.surfaceHost.modules[""] = module
            boundJSON = []; storageAtBind = []
            session.surfaceHost.surface(view: canvas, name: "storage-fixture", values: Data("[]".utf8))
            XCTAssertEqual(storagePaths.last, [session.appFileRoots["data"]!, session.appFileRoots["cache"]!, session.appFileRoots["tmp"]!])
            XCTAssertEqual(boundJSON.count, 1)
            XCTAssertEqual(storageAtBind, [storagePaths.count])
            let file = try XCTUnwrap(session.pickerHost.appFile("app:/cache/snapshot.png"))
            defer { try? file.close() }
            let bytes = try XCTUnwrap(file.readToEnd())
            XCTAssertEqual(bytes, storageSnapshot)
            let image = try XCTUnwrap(CGImageSourceCreateWithData(bytes as CFData, nil))
            XCTAssertNotNil(CGImageSourceCreateImageAtIndex(image, 0, nil))
            session.surfaceHost.surface(view: canvas, name: "storage-fixture", values: Data("[1]".utf8))
        }
        XCTAssertEqual(storagePaths.count, 2)
        XCTAssertNotEqual(storagePaths[0], storagePaths[1])
    }
    func testGpuModuleFollowsTheAgentMotionPreference() {
        let previous = DisplayPreferences.agent
        defer { DisplayPreferences.agent = previous }
        DisplayPreferences.agent = (true, false)
        motionPreferences = []
        let (session, _, _) = fixture(reducedMotion: { motionPreferences.append($0) })
        defer { session.destroy() }
        XCTAssertEqual(motionPreferences, [true])
        DisplayPreferences.agent = (false, false)
        waitForMainQueue()
        XCTAssertEqual(motionPreferences, [true, false])
        DisplayPreferences.agent = (false, true)
        waitForMainQueue()
        XCTAssertEqual(motionPreferences, [true, false])
        DisplayPreferences.agent = (true, true)
        waitForMainQueue()
        XCTAssertEqual(motionPreferences, [true, false, true])
    }
    func testArchivedGpuFrameworksKeepTheBakedDigestAndDevelopmentDylibPath() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: directory) }
        for (artifact, name) in [("", "ExactGpu"), ("title-sky", "ExactGpu_title_sky")] {
            let loose = directory.appendingPathComponent(GpuModule.loadName(artifact: artifact)).path
            XCTAssertEqual(GpuModule.embeddedPath(directory: directory.path, artifact: artifact), loose)
            let framework = directory.appendingPathComponent("\(name).framework")
            try FileManager.default.createDirectory(at: framework, withIntermediateDirectories: true)
            let binary = framework.appendingPathComponent(name), bytes = Data("signed GPU product".utf8)
            try bytes.write(to: binary)
            let path = GpuModule.embeddedPath(directory: directory.path, artifact: artifact)
            XCTAssertEqual(path, binary.path)
            let card: [String: Any] = ["app": "test.app", "cohort": "cohort",
                "sha256": SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()]
            let embedded: [String: Any] = artifact.isEmpty ? ["gpu": card] : ["gpuModules": [artifact: card]]
            let compat: [String: Any] = ["id": "cohort", "inputs": ["app": "test.app"], "embedded": embedded]
            XCTAssertNil(GpuModule.verify(path: path, compat: compat, artifact: artifact))
            try Data("changed after bake".utf8).write(to: binary)
            XCTAssertTrue(try XCTUnwrap(GpuModule.verify(path: path, compat: compat, artifact: artifact)).message.contains("digest mismatch"))
        }
    }
    override class func setUp() { super.setUp(); ExactSurfaces.install() } // LLP 1047.001 D4
    func fixture(reducedMotion: GpuModule.SeekableFn? = nil) -> (ExactSession, NodeView, NodeView) {
        #if os(macOS)
        _ = NSApplication.shared
        #endif
        let s = ExactApp.shared.makeSession(label: "control-test")
        let m = GpuModule(create: { _, _, _, _, _ in 1 }, bind: { _, p, n in
                storageAtBind.append(storagePaths.count)
                if let p { boundJSON.append(Data(bytes: p, count: n)) }
                if let p, let object = try? JSONSerialization.jsonObject(with: Data(bytes:p, count:n)) as? NSDictionary { boundObjects.append(object) }; return 0
            },
            render: { _, _, _, _, _ in 0 }, dirty: { _ in 0 }, destroy: { _ in },
            texture: { _, _, _, _, _ in 0 }, textureMetal: nil, sync: nil,
            childrenMode: { _ in 0 }, readback: { _, _, _, _, _, _, _ in 0 },
            child: { _, _, _, _, _, _, _, _, _, _, _, _ in 0 }, childrenCount: { _, _ in 0 }, placement: { _, _, _, _ in 0 },
            shader: nil, validateShader: nil, clearShaders: nil, errorLen: { 0 }, errorPtr: { nil },
            wantsInput: { _ in 1 }, input: { sid, p, n in
                let event = (try? JSONSerialization.jsonObject(with: Data(bytes:p!, count:n))) as? [String: Any] ?? [:]
                controlEvents.append(event)
                onControlEvent?(sid, event)
                return controlInputStatus
            }, messages: nil, published: nil, agent: { _, _, _ in recoveryLength }, outPtr: { UnsafePointer(recoveryReply) })
        if let reducedMotion { m.followReducedMotion(reducedMotion) }
        s.surfaceHost.modules[""] = m; s.surfaceHost.attempted = [""]
        let canvas = NodeView(id:100, kind:"canvas", presenter:s.presenter)
        let button = NodeView(id:101, kind:"button", presenter:s.presenter)
        canvas.frame = CGRect(x:0,y:0,width:200,height:200); button.frame=CGRect(x:0,y:0,width:100,height:100)
        canvas.addSubview(button); button.props["action"] = "jump"
        s.presenter.root.addSubview(canvas); s.presenter.views[100] = canvas; s.presenter.views[101] = button
        let e = CanvasesHost.Entry(view:canvas, name:"world", values:Data("[]".utf8)); e.id=1; e.wantsInput=true; e.module=m
        s.surfaceHost.entries[100]=e; canvas.canvasInput=CanvasInputHost(view:canvas)
        return (s, canvas, button)
    }
    #if os(macOS)
    /// A canvas that wants input still dispatches the node's own
    /// `contextmenu` and `wheel` beside the module's input (review b5-b 2).
    func testAnInputCanvasStillHearsItsContextmenuAndWheel() {
        let (s, canvas, _) = fixture(); defer { s.destroy() }
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        // The tree fills the window, so a point on the canvas hits it.
        var above: NSView? = canvas.superview
        while let v = above, v !== s.presenter.viewport { v.frame = s.presenter.viewport.bounds; above = v.superview }
        canvas.handlers = ["contextmenu", "wheel"]
        let hit = s.presenter.viewport.hitTest(s.presenter.viewport.superview?.convert(canvas.convert(NSPoint(x:150,y:150), to:nil), from:nil) ?? .zero)
        XCTAssertTrue(hit === canvas, "the point is the canvas's: \(String(describing: hit))")
        var heard: [UInt32] = []
        s.presenter.onClipboard = { _, kind, _ in heard.append(kind) }
        controlEvents = []
        let point = canvas.convert(NSPoint(x:150,y:150), to:nil)
        let right = NSEvent.mouseEvent(with:.rightMouseDown,location:point,modifierFlags:[],timestamp:0,windowNumber:window.windowNumber,context:nil,eventNumber:0,clickCount:1,pressure:1)!
        canvas.rightMouseDown(with: right)
        let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: -3, wheel2: 0, wheel3: 0)!
        cg.location = CGPoint(x: point.x, y: (NSScreen.screens.first?.frame.height ?? 0) - point.y)
        let scroll = NSEvent(cgEvent: cg)!
        XCTAssertTrue(canvas.canvasInput?.wheel(scroll) == true, "the module takes this wheel")
        canvas.scrollWheel(with: scroll)
        let up = NSEvent.mouseEvent(with:.rightMouseUp,location:point,modifierFlags:[],timestamp:0,windowNumber:window.windowNumber,context:nil,eventNumber:0,clickCount:1,pressure:0)!
        XCTAssertTrue(canvas.canvasInput?.pointer(up, phase: "up") == true, "the module held the secondary button")
        XCTAssertEqual(heard, [10, 37], "and the node its contextmenu and wheel")
        withExtendedLifetime(window) {}
    }
    func testE11ActionAndSliderKeepPointerFocus() {
        let (s, _, button) = fixture(); defer { s.destroy() }
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        XCTAssertTrue(window.makeFirstResponder(button))
        button.finishPointerPress()
        XCTAssertTrue(window.firstResponder === button)
        button.props.removeValue(forKey:"action");button.props["accessibilityRole"]="slider"
        button.finishPointerPress()
        XCTAssertTrue(window.firstResponder === button)
        withExtendedLifetime(window) {}
    }
    func testE11NewAutofocusRunsAfterCanvasPointerHandoff() {
        let (s, canvas, button) = fixture(); defer { s.destroy() }
        button.props.removeValue(forKey:"action")
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        XCTAssertTrue(window.makeFirstResponder(button))
        let next=NodeView(id:102,kind:"button",presenter:s.presenter)
        next.frame=CGRect(x:0,y:100,width:100,height:50);next.props["autofocus"]="true"
        canvas.addSubview(next);s.presenter.views[102]=next
        s.presenter.syncAccessibility()
        button.finishPointerPress()
        XCTAssertTrue(window.firstResponder === next)
        // Explicit focus selected by the committed route cannot be stolen.
        button.finishPointerPress();XCTAssertTrue(window.firstResponder === next)
        withExtendedLifetime(window) {}
    }
    func testR15PointerButtonReturnsSpaceToCanvasAndKeyboardKeepsFocus() {
        keyboardNavigation(true) // Tab reaches the button below (LLP 1115.000 D7.2)
        let (s, canvas, button) = fixture(); defer { s.destroy() }
        button.props.removeValue(forKey:"action"); button.handlers.insert("press")
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        let key=NSEvent.keyEvent(with:.keyDown,location:.zero,modifierFlags:[],timestamp:1,windowNumber:window.windowNumber,context:nil,characters:" ",charactersIgnoringModifiers:" ",isARepeat:false,keyCode:49)!
        XCTAssertTrue(window.makeFirstResponder(button))
        button.pressed=true
        let point=button.convert(NSPoint(x:10,y:10),to:nil)
        let up=NSEvent.mouseEvent(with:.leftMouseUp,location:point,modifierFlags:[],timestamp:0,windowNumber:window.windowNumber,context:nil,eventNumber:0,clickCount:1,pressure:0)!
        button.mouseUp(with:up)
        XCTAssertFalse(window.firstResponder === button)
        controlEvents.removeAll()
        (window.firstResponder as? NodeView)?.keyDown(with:key)
        XCTAssertTrue(controlEvents.contains { $0["code"] as? String == "Space" && $0["down"] as? Bool == true })
        canvas.nextKeyView=button; window.selectNextKeyView(canvas)
        XCTAssertTrue(window.firstResponder === button)
        controlEvents.removeAll(); button.keyDown(with:key)
        XCTAssertTrue(window.firstResponder === button)
        XCTAssertFalse(controlEvents.contains { $0["code"] as? String == "Space" })
        let ordinary=NodeView(id:102,kind:"button",presenter:s.presenter)
        ordinary.frame=CGRect(x:220,y:0,width:100,height:100); ordinary.handlers.insert("press")
        s.presenter.root.addSubview(ordinary); s.presenter.views[102]=ordinary
        XCTAssertTrue(window.makeFirstResponder(ordinary)); ordinary.pressed=true
        let ordinaryPoint=ordinary.convert(NSPoint(x:10,y:10),to:nil)
        let ordinaryUp=NSEvent.mouseEvent(with:.leftMouseUp,location:ordinaryPoint,modifierFlags:[],timestamp:0,windowNumber:window.windowNumber,context:nil,eventNumber:0,clickCount:1,pressure:0)!
        ordinary.mouseUp(with:ordinaryUp)
        XCTAssertTrue(window.firstResponder === ordinary)
        controlEvents.removeAll(); ordinary.keyDown(with:key)
        XCTAssertTrue(window.firstResponder === ordinary)
        XCTAssertFalse(controlEvents.contains { $0["code"] as? String == "Space" })
        withExtendedLifetime((window,canvas)) {}
    }
    func testDetachedPointerButtonReturnsRawKeyToOriginalCanvas() {
        let (s, canvas, button) = fixture(); defer { s.destroy() }
        button.props.removeValue(forKey:"action"); button.handlers.insert("press")
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        s.presenter.onPress = { _ in
            s.presenter.apply(wireBatch([["op":"destroy","id":Int(button.id)]]))
        }
        XCTAssertTrue(window.makeFirstResponder(button)); button.pressed=true
        let point=button.convert(NSPoint(x:10,y:10),to:nil)
        let event=NSEvent.mouseEvent(with:.leftMouseUp,location:point,modifierFlags:[],timestamp:0,windowNumber:window.windowNumber,context:nil,eventNumber:0,clickCount:1,pressure:0)!
        button.mouseUp(with:event)
        XCTAssertTrue(window.firstResponder === canvas)
        controlEvents=[]
        let raw=NSEvent.keyEvent(with:.keyDown,location:.zero,modifierFlags:[],timestamp:1,windowNumber:window.windowNumber,context:nil,characters:"x",charactersIgnoringModifiers:"x",isARepeat:false,keyCode:7)!
        window.sendEvent(raw)
        XCTAssertTrue(controlEvents.contains { $0["code"] as? String == "KeyX" && $0["down"] as? Bool == true })
        withExtendedLifetime(window) {}
    }
    /// Space presses the focused button (LLP 1115.000 D7.3), and the press
    /// that removes it hands the keys back to its canvas; Return presses no
    /// merely focused button, so it stays.
    func testDetachedKeyboardButtonReturnsSpaceToOriginalCanvasAndReturnPressesNothing() {
        for (characters,keyCode,presses): (String,UInt16,Bool) in [("\r",36,false),(" ",49,true)] {
            let (s, canvas, button) = fixture()
            button.props.removeValue(forKey:"action"); button.handlers.insert("press")
            let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
            window.contentView=s.presenter.viewport
            XCTAssertTrue(window.makeFirstResponder(button))
            var pressed=0
            s.presenter.onPress = { _ in
                pressed+=1
                s.presenter.apply(wireBatch([["op":"destroy","id":Int(button.id)]]))
            }
            let event=NSEvent.keyEvent(with:.keyDown,location:.zero,modifierFlags:[],timestamp:1,windowNumber:window.windowNumber,context:nil,characters:characters,charactersIgnoringModifiers:characters,isARepeat:false,keyCode:keyCode)!
            window.sendEvent(event)
            XCTAssertEqual(pressed,presses ? 1 : 0)
            XCTAssertTrue(window.firstResponder === (presses ? canvas : button))
            s.destroy(); withExtendedLifetime(window) {}
        }
    }
    func testDetachedButtonDoesNotStealExplicitFocusOrReviveRemovedCanvas() {
        do {
            let (s, canvas, button) = fixture(); defer { s.destroy() }
            button.props.removeValue(forKey:"action"); button.handlers.insert("press")
            let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
            window.contentView=s.presenter.viewport
            let explicit=NodeView(id:102,kind:"button",presenter:s.presenter); explicit.frame=CGRect(x:220,y:0,width:100,height:100)
            s.presenter.root.addSubview(explicit); s.presenter.views[102]=explicit
            XCTAssertTrue(window.makeFirstResponder(button))
            s.presenter.onPress = { _ in
                s.presenter.apply(wireBatch([["op":"destroy","id":Int(button.id)]]))
                XCTAssertTrue(window.makeFirstResponder(explicit))
            }
            let space=NSEvent.keyEvent(with:.keyDown,location:.zero,modifierFlags:[],timestamp:1,windowNumber:window.windowNumber,context:nil,characters:" ",charactersIgnoringModifiers:" ",isARepeat:false,keyCode:49)!
            window.sendEvent(space)
            XCTAssertTrue(window.firstResponder === explicit)
            withExtendedLifetime((window,canvas)) {}
        }
        do {
            let (s, canvas, button) = fixture(); defer { s.destroy() }
            button.props.removeValue(forKey:"action"); button.handlers.insert("press")
            let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
            window.contentView=s.presenter.viewport
            XCTAssertTrue(window.makeFirstResponder(button))
            s.presenter.onPress = { _ in
                s.presenter.apply(wireBatch([["op":"destroy","id":Int(button.id)],["op":"destroy","id":Int(canvas.id)]]))
            }
            let space=NSEvent.keyEvent(with:.keyDown,location:.zero,modifierFlags:[],timestamp:1,windowNumber:window.windowNumber,context:nil,characters:" ",charactersIgnoringModifiers:" ",isARepeat:false,keyCode:49)!
            window.sendEvent(space)
            XCTAssertFalse(window.firstResponder === canvas)
            XCTAssertNil(canvas.window)
            withExtendedLifetime(window) {}
        }
    }
    #endif
    func testR13NamedAndEmptyArgumentsSurviveBatchBinding() {
        let (s,_,_)=fixture();defer {s.destroy()}
        for values: [String:Any] in [["restart":false,"seed":7,"paused":true], [:]] {
            boundObjects.removeAll()
            s.apply(wireBatch([["op":"surface","id":100,"name":"world","values":values]]))
            XCTAssertEqual(boundObjects.last,values as NSDictionary)
        }
    }
    func testSurfaceArgumentsKeepSourceOrderThroughBatchBinding() {
        let (s, _, _) = fixture(); defer { s.destroy() }
        let module = s.surfaceHost.modules[""]!
        for stamped in [false, true] {
            module.bindAt = stamped ? { _, p, n, _ in
                if let p { boundJSON.append(Data(bytes: p, count: n)) }
                return 0
            } : nil
            for values in [
                #"{"zebra":2,"src":"noise","alpha":[1,2],"gain":3,"flag":true}"#,
                #"{"flag":false,"alpha":{"second":2,"first":1},"zebra":null}"#,
                "{}", #"[{"second":2,"first":1},true,null]"#, "[]"
            ] {
                for op in [
                    #"{"op":"surface","id":100,"name":"world","values":\#(values)}"#,
                    #"{"values":\#(values),"id":100,"name":"world","op":"surface"}"#
                ] {
                    boundJSON.removeAll()
                    let batch = Batch.decode(Data(#"{"ops":[\#(op)]}"#.utf8))
                    XCTAssertNil(batch.error)
                    s.apply(batch)
                    XCTAssertEqual(boundJSON.map { String(decoding: $0, as: UTF8.self) }, [values])
                }
            }
        }
    }
    func testContactIdentityIncludesCanvasAndReleaseRequest() {
        let (s, canvas, button) = fixture(); defer { s.destroy() }
        #if os(macOS)
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        #else
        let window=UIWindow(frame:CGRect(x:0,y:0,width:400,height:200)); window.addSubview(s.presenter.viewport)
        #endif
        let other=NodeView(id:200,kind:"canvas",presenter:s.presenter), second=NodeView(id:201,kind:"button",presenter:s.presenter)
        s.presenter.root.addSubview(other); other.addSubview(second); second.props["action"]="jump"
        s.presenter.views[200]=other; s.presenter.views[201]=second
        other.canvasInput=CanvasInputHost(view:other)
        let e=CanvasesHost.Entry(view:other,name:"other",values:Data("[]".utf8)); e.id=2; e.wantsInput=true; e.module=s.surfaceHost.modules[""]; s.surfaceHost.entries[200]=e
        XCTAssertTrue(button.control("down",id:1)); XCTAssertTrue(second.control("down",id:1))
        XCTAssertTrue(second.control("up",id:1)); XCTAssertNotNil(s.surfaceHost.entries[100]!.controls[1]); XCTAssertNil(e.controls[1])
        XCTAssertTrue(second.control("down",id:1))
        XCTAssertEqual(s.surfaceHost.releaseContact(["id":200,"contact":1,"phase":"cancel"])?["delivery"] as? String,"recognized")
        XCTAssertNotNil(s.surfaceHost.entries[100]!.controls[1]); XCTAssertNil(e.controls[1])
        withExtendedLifetime((window,canvas)) {}
    }
    func testRestoredContactCancelsWhenItsControlUnmounts() {
        let (s, _, button) = fixture(); defer { s.destroy() }
        let m = s.surfaceHost.modules[""]!, e = s.surfaceHost.entries[100]!
        let bytes = Array("{\"world\":{\"restored\":true,\"input\":{\"controlContacts\":[{\"id\":7,\"action\":\"jump\"}]}}}".utf8)
        bytes.withUnsafeBufferPointer { recoveryReply.update(from:$0.baseAddress!,count:$0.count) }
        recoveryLength = UInt32(bytes.count)
        e.restorePending = true; s.surfaceHost.finishRestore(m, e)
        XCTAssertEqual(e.controls[7]?.node, button.id)
        controlEvents = []; button.forget()
        XCTAssertTrue(e.controls.isEmpty)
        XCTAssertEqual(controlEvents.last?["phase"] as? String, "cancel")
    }
    func testR12BlurClearsRestoredOwnership() {
        let (s,canvas,button)=fixture(); defer {s.destroy()}
        #if os(macOS)
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false);window.contentView=s.presenter.viewport
        #else
        let window=UIWindow(frame:CGRect(x:0,y:0,width:400,height:200));window.addSubview(s.presenter.viewport)
        #endif
        defer {withExtendedLifetime(window) {}}
        let e=s.surfaceHost.entries[100]!
        e.controls[7]=SurfaceControl(node:button.id,name:"jump",offset:.zero,position:.zero)
        controlEvents=[];canvas.canvasInput!.blur()
        XCTAssertTrue(e.controls.isEmpty)
        XCTAssertEqual(controlEvents.map {$0["phase"] as? String ?? $0["t"] as? String ?? ""},["cancel","blur"])
    }
    func testR12DuplicateActionsDoNotGuessRestoredNode() {
        let (s,canvas,first)=fixture(); defer {s.destroy()}
        let second=NodeView(id:102,kind:"button",presenter:s.presenter)
        second.props["action"]="jump";canvas.addSubview(second);s.presenter.views[102]=second
        let e=s.surfaceHost.entries[100]!,m=s.surfaceHost.modules[""]!
        let bytes=Array("{\"world\":{\"restored\":true,\"input\":{\"controlContacts\":[{\"id\":7,\"action\":\"jump\"}]}}}".utf8)
        bytes.withUnsafeBufferPointer {recoveryReply.update(from:$0.baseAddress!,count:$0.count)};recoveryLength=UInt32(bytes.count)
        e.restorePending=true;s.surfaceHost.finishRestore(m,e)
        XCTAssertEqual(e.controls[7]?.node,canvas.id)
        second.forget();second.removeFromSuperview();s.presenter.views.removeValue(forKey:second.id);s.surfaceHost.cancelMovedControls();XCTAssertNotNil(e.controls[7])
        first.forget();first.removeFromSuperview();s.presenter.views.removeValue(forKey:first.id);s.surfaceHost.cancelMovedControls();XCTAssertNil(e.controls[7])
    }
    func testR12ReparentAndCrossViewRelease() {
        let (s,canvas,button)=fixture(); defer {s.destroy()}
        #if os(macOS)
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:400,height:200),styleMask:[.borderless],backing:.buffered,defer:false);window.contentView=s.presenter.viewport
        #else
        let window=UIWindow(frame:CGRect(x:0,y:0,width:400,height:200));window.addSubview(s.presenter.viewport)
        #endif
        let other=NodeView(id:200,kind:"canvas",presenter:s.presenter),second=NodeView(id:201,kind:"button",presenter:s.presenter)
        s.presenter.root.addSubview(other);other.addSubview(second);second.props["action"]="jump"
        s.presenter.views[200]=other;s.presenter.views[201]=second;other.canvasInput=CanvasInputHost(view:other)
        let e=CanvasesHost.Entry(view:other,name:"other",values:Data("[]".utf8));e.id=2;e.wantsInput=true;e.module=s.surfaceHost.modules[""];s.surfaceHost.entries[200]=e
        XCTAssertTrue(button.control("down",id:7));XCTAssertTrue(second.control("up",id:7));XCTAssertTrue(s.surfaceHost.entries[100]!.controls.isEmpty)
        XCTAssertTrue(button.control("down",id:8));other.addSubview(button)
        s.presenter.apply(wireBatch([]))
        XCTAssertTrue(s.surfaceHost.entries[100]!.controls.isEmpty)
        withExtendedLifetime((window,canvas)) {}
    }
    func testCanvasRecreatedWhileRecoveryIsPendingGetsInitialClock() {
        let (s, canvas, _) = fixture(); defer { s.destroy() }
        let m=s.surfaceHost.modules[""]!; m.canvases.add(s.surfaceHost)
        replacementLost=true
        let bytes=Array("{\"status\":\"recovered\"}".utf8)
        bytes.withUnsafeBufferPointer { recoveryReply.update(from:$0.baseAddress!,count:$0.count) }; recoveryLength=UInt32(bytes.count)
        m.deviceLost={ replacementLost }; m.recover={ replacementLost=false; return recoveryLength }
        m.recoverDevice()
        let fresh=CanvasesHost.Entry(view:canvas,name:"fresh",values:Data("[]".utf8)); fresh.id=2; s.surfaceHost.entries[100]=fresh
        let done=expectation(description:"recovery")
        DispatchQueue.main.asyncAfter(deadline:.now()+0.05) { done.fulfill() }; wait(for:[done],timeout:2)
        XCTAssertEqual(m.deliveryClock(fresh,now:300)["now"] as? Double,300)
    }
    #if os(macOS)
    func testControlPreservesTextEditor() {
        let (s,_,button)=fixture(); defer { s.destroy() }
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:200,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        let editor=NSTextView(frame:NSRect(x:0,y:100,width:100,height:50)); s.presenter.root.addSubview(editor)
        XCTAssertTrue(window.makeFirstResponder(editor)); XCTAssertTrue(button.control("down",id:7))
        XCTAssertTrue(window.firstResponder === editor)
        XCTAssertTrue(button.controlKey("Space",down:true))
        XCTAssertTrue(window.firstResponder === editor)
        XCTAssertNotNil(s.surfaceHost.entries[100]!.controls[4294967294])
        XCTAssertTrue(button.controlKey("Space",down:false))
        controlEvents=[]
        let reply=s.agentInstance.type(["id":Int(button.id),"key":"Space"])
        XCTAssertNil(reply["error"])
        XCTAssertEqual(controlEvents.filter {$0["t"] as? String == "control"}.map {$0["phase"] as? String ?? ""},["down","up"])
        XCTAssertTrue(window.firstResponder === editor)
        withExtendedLifetime(window) {}
    }
    func testRawCanvasPointerPreservesTextEditor() {
        let (s, canvas, _) = fixture(); defer { s.destroy() }
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:200,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        let editor=NSTextView(frame:NSRect(x:0,y:100,width:100,height:50)); s.presenter.root.addSubview(editor)
        XCTAssertTrue(window.makeFirstResponder(editor))
        XCTAssertTrue(canvas.focusSurfacePointer())
        XCTAssertTrue(window.firstResponder === editor); withExtendedLifetime(window) {}
    }
    #endif
    func testResultThreeRetriesReplacementLossWithoutDeviceObserverAndScopesRedelivery() {
        let (s, canvas, _) = fixture(); defer { s.destroy() }
        let m = s.surfaceHost.modules[""]!, e = s.surfaceHost.entries[100]!
        m.canvases.add(s.surfaceHost); replacements = 0; replacementLost = true
        let bytes = Array("{\"status\":\"recovered\"}".utf8)
        bytes.withUnsafeBufferPointer { recoveryReply.update(from:$0.baseAddress!,count:$0.count) }; recoveryLength=UInt32(bytes.count)
        m.deviceLost = { replacementLost }
        m.recover = { replacements += 1; replacementLost = replacements == 1; return recoveryLength }
        s.surfaceHost.rendered(e, 3); s.surfaceHost.rendered(e, 3)
        let done = expectation(description:"replacement retry")
        DispatchQueue.main.asyncAfter(deadline:.now()+0.3) { done.fulfill() }
        wait(for:[done],timeout:2)
        XCTAssertEqual(replacements,2); XCTAssertEqual(m.lossGeneration,1)
        XCTAssertNil(m.deliveryClock(e,now:100)["now"])
        XCTAssertNotNil(m.deliveryClock(e,now:200)["now"])
        let fresh = CanvasesHost.Entry(view:canvas,name:"new",values:Data("[]".utf8))
        XCTAssertEqual(m.deliveryClock(fresh,now:300)["now"] as? Double,300)
    }
    #if os(macOS)
    /// The platformer's diary, R8: a key the agent types at a world's canvas
    /// takes the keyboard's route, as on the web — the canvas's `key`
    /// handlers hear it, and one that prevents it keeps it from the world.
    func testAgentCanvasKeyReachesKeyHandlersAndPreventedOnesStopThere() {
        let (s, canvas, _) = fixture(); defer { s.destroy() }
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:200,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        canvas.handlers.insert("key")
        var heard: [String] = [], prevent = false
        s.presenter.onKey = { id, name in heard.append("\(id) \(name)"); if prevent { s.presenter.defaultPrevented = true } }
        controlEvents = []
        let agent = s.agentInstance
        XCTAssertNil(agent.type(["id": 100, "key": "KeyO"])["error"])
        XCTAssertEqual(heard, ["100 o"])
        XCTAssertEqual(controlEvents.compactMap { $0["code"] as? String }, ["KeyO", "KeyO"], "a key nothing prevents reaches the world too")
        prevent = true; heard = []; controlEvents = []
        XCTAssertNil(agent.type(["id": 100, "key": "KeyO"])["error"])
        XCTAssertEqual(heard, ["100 o"])
        XCTAssertTrue(controlEvents.isEmpty, "a prevented key goes no further")
        withExtendedLifetime(window) {}
    }
    func testAgentCanvasModifierEdgesUseFlagsAndKeepSideIdentity() {
        let (s, canvas, _) = fixture(); defer { s.destroy() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 200), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = s.presenter.viewport
        XCTAssertTrue(canvas.focusSurfacePointer())
        XCTAssertTrue(window.firstResponder === canvas)
        let agent = s.agentInstance
        controlEvents = []
        for code in ["ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight"] {
            XCTAssertNil(agent.type(["id": 100, "key": code, "phase": "down"])["error"])
            XCTAssertNil(agent.type(["id": 100, "key": code, "phase": "up"])["error"])
        }
        let edges = controlEvents.filter { $0["t"] as? String == "key" }
        XCTAssertEqual(edges.map { edge in
            let code = edge["code"] as? String ?? ""
            let phase = edge["down"] as? Bool == true ? "down" : "up"
            return code + " " + phase
        }, [
            "ControlLeft down", "ControlLeft up", "ControlRight down", "ControlRight up",
            "ShiftLeft down", "ShiftLeft up", "ShiftRight down", "ShiftRight up",
            "AltLeft down", "AltLeft up", "AltRight down", "AltRight up",
            "MetaLeft down", "MetaLeft up", "MetaRight down", "MetaRight up",
        ])

        // Duplicate down keeps side bit set (stays down, never toggles to up), and repeat does not send a second flagsChanged.
        controlEvents = []
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft", "phase": "down"])["error"])
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft", "phase": "down"])["error"])
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft", "phase": "down", "repeat": true])["error"])
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft", "phase": "up"])["error"])
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft", "phase": "up"])["error"])
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" }.map { "\($0["code"]!) \($0["down"] as? Bool == true ? "down" : "up")" }, [
            "ControlLeft down", "ControlLeft down", "ControlLeft up",
        ], "duplicate down never flips to up, repeat skips duplicate flagsChanged, and unmatched up is dropped")

        // Held-key releaseKey path (used by `type world key ControlLeft for <ms>`).
        controlEvents = []
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft", "phase": "down", "releaseKey": "hold-ctrl"])["error"])
        XCTAssertNotNil(agent.keyReleases["hold-ctrl"], "down with releaseKey registers a release handler")
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" }.map { "\($0["code"]!) \($0["down"] as? Bool == true ? "down" : "up")" }, ["ControlLeft down"])
        let released = agent.releaseCanvasKey(["phase": "up", "releaseKey": "hold-ctrl"])
        XCTAssertEqual(released?["phase"] as? String, "up")
        XCTAssertNil(released?["error"])
        XCTAssertNil(agent.keyReleases["hold-ctrl"], "releaseCanvasKey consumes the registered release handler")
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" }.map { "\($0["code"]!) \($0["down"] as? Bool == true ? "down" : "up")" }, ["ControlLeft down", "ControlLeft up"])

        // Prevented down (both combined and split down+up) must not leak a stray up edge to the canvas.
        controlEvents = []
        canvas.handlers.insert("key")
        canvas.handlers.insert("keyup")
        var prevent = true, heard: [String] = []
        s.presenter.onKey = { _, press in
            heard.append("\(press.chord) \(press.code) \(press.up ? "up" : "down")\(press.repeats ? " repeat" : "")")
            if prevent && !press.up { s.presenter.defaultPrevented = true }
        }
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft"])["error"])
        XCTAssertEqual(heard, ["Control+Control ControlLeft down", "Control ControlLeft up"], "both key and keyup handlers hear exact lone modifier payloads")
        XCTAssertTrue(controlEvents.isEmpty, "a prevented modifier does not reach the canvas")
        heard = []
        XCTAssertNil(agent.type(["id": 100, "key": "ShiftLeft", "phase": "down"])["error"])
        XCTAssertNil(agent.type(["id": 100, "key": "ShiftLeft", "phase": "up"])["error"])
        XCTAssertEqual(heard, ["Shift+Shift ShiftLeft down", "Shift ShiftLeft up"])
        XCTAssertTrue(controlEvents.isEmpty, "unpaired up after prevented split down must not leak a stray up edge to the canvas")
        prevent = false
        heard = []
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft", "phase": "down", "repeat": true])["error"])
        XCTAssertEqual(heard, ["Control+Control ControlLeft down repeat"], "repeat lone modifier still reaches key handlers with repeats=true")
        XCTAssertTrue(controlEvents.isEmpty, "repeat lone modifier does not send a duplicate flagsChanged edge to the canvas")
        heard = []
        XCTAssertNil(agent.type(["id": 100, "key": "ControlLeft"])["error"])
        XCTAssertEqual(heard, ["Control+Control ControlLeft down", "Control ControlLeft up"])
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" }.count, 2)
        withExtendedLifetime(window) {}
    }
    func testAgentCancelClearsMouseContact() {
        let (s,_,_) = fixture(); defer { s.destroy() }
        let window=NSWindow(contentRect:NSRect(x:0,y:0,width:200,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        let agent=s.agentInstance
        let down=agent.contact("down",["id":100,"x":50.0,"y":50.0])
        XCTAssertEqual(down["delivery"] as? String,"platform"); XCTAssertNotNil(agent.contact)
        let reply=agent.contact("cancel",[:])
        XCTAssertEqual(reply["delivery"] as? String,"platform"); XCTAssertNil(agent.contact)
        XCTAssertNil(agent.contactWindow)
        withExtendedLifetime(window) {}
    }
    func testSurfaceControlFocusKeepsHeldKeysAndExternalFocusOrEditorBlurs() {
        let (s, canvas, jump) = fixture(); defer { s.destroy() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 300, height: 200), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = s.presenter.viewport
        let external = NodeView(id: 102, kind: "button", presenter: s.presenter)
        external.frame = NSRect(x: 210, y: 0, width: 80, height: 40)
        s.presenter.root.addSubview(external); s.presenter.views[102] = external
        let editor = NSTextView(frame: NSRect(x: 110, y: 110, width: 80, height: 40))
        canvas.addSubview(editor)

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        let down = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 1, windowNumber: window.windowNumber, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13)!
        let up = NSEvent.keyEvent(with: .keyUp, location: .zero, modifierFlags: [], timestamp: 2, windowNumber: window.windowNumber, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13)!
        window.sendEvent(down)
        XCTAssertTrue(jump.control("down", id: 1, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(window.firstResponder === jump)
        XCTAssertTrue(jump.control("up", id: 1, point: CGPoint(x: 10, y: 10)))
        waitForMainQueue()
        window.sendEvent(up)

        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" }, "clicking a surface control inside the canvas must not blur held keys")
        let keyPhases = controlEvents.filter { $0["t"] as? String == "key" && $0["code"] as? String == "KeyW" }
            .compactMap { $0["down"] as? Bool }
        XCTAssertEqual(keyPhases, [true, false])

        controlEvents = []
        XCTAssertTrue(window.makeFirstResponder(external))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "leaving a surface control for external focus blurs")

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        XCTAssertTrue(window.makeFirstResponder(editor))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "focusing an editor inside the canvas blurs")
        withExtendedLifetime(window) {}
    }
    func testMacModifierReleaseOnSurfaceControlAndFocusBoundaries() throws {
        let (s, canvas, jump) = fixture(); defer { s.destroy() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 320, height: 220), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = s.presenter.viewport
        let external = NodeView(id: 102, kind: "button", presenter: s.presenter)
        external.frame = NSRect(x: 210, y: 0, width: 80, height: 40)
        s.presenter.root.addSubview(external); s.presenter.views[102] = external
        let externalEditor = NSTextView(frame: NSRect(x: 210, y: 60, width: 80, height: 40))
        s.presenter.root.addSubview(externalEditor)
        let innerInput = NodeView(id: 103, kind: "input", presenter: s.presenter)
        innerInput.frame = NSRect(x: 110, y: 110, width: 80, height: 30)
        canvas.addSubview(innerInput); s.presenter.views[103] = innerInput
        let innerField = try XCTUnwrap(innerInput.field)
        let embeddedButton = NSButton(title: "Raw", target: nil, action: nil)
        embeddedButton.frame = NSRect(x: 110, y: 10, width: 60, height: 30)
        canvas.addSubview(embeddedButton)

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        let shiftDown = NSEvent.keyEvent(with: .flagsChanged, location: .zero, modifierFlags: [.shift, NSEvent.ModifierFlags(rawValue: UInt(NX_DEVICELSHIFTKEYMASK))], timestamp: 1, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 56)!
        let shiftUp = NSEvent.keyEvent(with: .flagsChanged, location: .zero, modifierFlags: [], timestamp: 2, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 56)!
        window.sendEvent(shiftDown)
        XCTAssertTrue(jump.control("down", id: 1, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(window.firstResponder === jump)
        XCTAssertTrue(jump.control("up", id: 1, point: CGPoint(x: 10, y: 10)))
        window.sendEvent(shiftUp)
        waitForMainQueue()
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" })
        let shiftEdges = controlEvents.filter { $0["t"] as? String == "key" && $0["code"] as? String == "ShiftLeft" }
            .compactMap { $0["down"] as? Bool }
        XCTAssertEqual(shiftEdges, [true, false], "Shift release reaches the canvas through a focused surface control")

        controlEvents = []
        XCTAssertTrue(jump.controlKey("Space", down: true))
        XCTAssertTrue(window.makeFirstResponder(external))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "control" && $0["phase"] as? String == "cancel" })
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "a keyboard-held control does not suppress external blur")

        XCTAssertTrue(window.makeFirstResponder(jump))
        controlEvents = []
        XCTAssertTrue(jump.control("down", id: 5, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        waitForMainQueue()
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" }, "an editor outside the canvas keeps a held pointer control")
        XCTAssertTrue(jump.control("up", id: 5, point: CGPoint(x: 10, y: 10)))

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        XCTAssertTrue(window.makeFirstResponder(innerField))
        XCTAssertTrue(window.makeFirstResponder(canvas))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "same-turn return from an inner editor still blurs")

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        XCTAssertTrue(window.makeFirstResponder(embeddedButton))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "an embedded non-node NSButton does not count as canvas focus")

        let radio = NodeView(id: 104, kind: "control", presenter: s.presenter)
        radio.props["type"] = "radio"; radio.frame = NSRect(x: 110, y: 150, width: 30, height: 30)
        canvas.addSubview(radio); s.presenter.views[104] = radio
        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        XCTAssertTrue(window.makeFirstResponder(radio))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "focusing an in-canvas radio blurs the canvas")

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        let cmdDown = NSEvent.keyEvent(with: .flagsChanged, location: .zero, modifierFlags: [.command, NSEvent.ModifierFlags(rawValue: UInt(NX_DEVICELCMDKEYMASK))], timestamp: 3, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 55)!
        let cmdUp = NSEvent.keyEvent(with: .flagsChanged, location: .zero, modifierFlags: [], timestamp: 4, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 55)!
        window.sendEvent(cmdDown)
        XCTAssertTrue(jump.control("down", id: 6, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(jump.control("up", id: 6, point: CGPoint(x: 10, y: 10)))
        window.sendEvent(cmdUp)
        window.sendEvent(cmdDown)
        window.sendEvent(cmdUp)
        let metaEdges = controlEvents.filter { $0["t"] as? String == "key" && $0["code"] as? String == "MetaLeft" }
            .compactMap { $0["down"] as? Bool }
        XCTAssertEqual(metaEdges, [true, false], "Command held from canvas releases once on a surface control without duplicating")

        controlEvents = []
        let keyDown = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 5, windowNumber: window.windowNumber, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13)!
        window.sendEvent(keyDown)
        s.presenter.apply(wireBatch([["op": "destroy", "id": Int(jump.id)]]))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "destroying a focused surface control blurs the canvas")
        withExtendedLifetime(window) {}
    }

    func testBlurSurfaceStopsAfterDestroyDuringCancelAndStaleViewCheck() {
        let (s, canvas, jump) = fixture(); defer { onControlEvent = nil; s.destroy() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 200), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = s.presenter.viewport
        XCTAssertTrue(jump.control("down", id: 1, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(jump.control("down", id: 2, point: CGPoint(x: 12, y: 10)))
        controlEvents = []
        onControlEvent = { _, event in
            if event["t"] as? String == "control", event["phase"] as? String == "cancel" {
                s.surfaceHost.destroy(view: canvas.id)
            }
        }
        s.surfaceHost.blurSurface(of: canvas)
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "control" && $0["phase"] as? String == "cancel" }.count, 1, "destroying the surface during cancel stops further cancels")
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" }, "destroying the surface during cancel must not deliver a post-destroy blur")

        onControlEvent = nil
        let replacement = NodeView(id: 100, kind: "canvas", presenter: s.presenter)
        let entry = CanvasesHost.Entry(view: replacement, name: "world", values: Data("[]".utf8))
        entry.id = 2; entry.wantsInput = true; entry.module = s.surfaceHost.modules[""]
        s.surfaceHost.entries[100] = entry
        controlEvents = []
        s.surfaceHost.blurSurface(of: canvas)
        XCTAssertTrue(controlEvents.isEmpty, "a stale view with a reused id must not blur the replacement surface")

        let (s2, canvas2, jump2) = fixture(); defer { s2.destroy() }
        let window2 = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 200), styleMask: [.borderless], backing: .buffered, defer: false)
        window2.contentView = s2.presenter.viewport
        XCTAssertTrue(jump2.control("down", id: 1, point: CGPoint(x: 10, y: 10)))
        controlEvents = []
        onControlEvent = { _, event in
            if event["t"] as? String == "control", event["phase"] as? String == "cancel" {
                canvas2.canvasInput?.blur()
            }
        }
        s2.surfaceHost.blurSurface(of: canvas2)
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "blur" }.count, 1, "re-entrant blur during cancelControls sends a single blur")
        withExtendedLifetime((window, window2)) {}
    }

    func testUnfocusedHudRemovalKeepsCanvasDragAndExternalFocusReleasesHeldKeys() {
        let (s, canvas, jump) = fixture(); defer { s.destroy() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 320, height: 220), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = s.presenter.viewport
        var above: NSView? = canvas.superview
        while let v = above, v !== s.presenter.viewport { v.frame = s.presenter.viewport.bounds; above = v.superview }
        let externalEditor = NSTextView(frame: NSRect(x: 210, y: 0, width: 100, height: 40))
        s.presenter.root.addSubview(externalEditor)
        let hudLabel = NodeView(id: 104, kind: "text", presenter: s.presenter)
        hudLabel.frame = NSRect(x: 10, y: 120, width: 80, height: 20)
        canvas.addSubview(hudLabel); s.presenter.views[104] = hudLabel

        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        waitForMainQueue()
        controlEvents = []
        let start = canvas.convert(NSPoint(x: 150, y: 150), to: nil)
        let moved = canvas.convert(NSPoint(x: 170, y: 150), to: nil)
        let down = NSEvent.mouseEvent(with: .leftMouseDown, location: start, modifierFlags: [], timestamp: 1, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        let drag = NSEvent.mouseEvent(with: .leftMouseDragged, location: moved, modifierFlags: [], timestamp: 2, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        let up = NSEvent.mouseEvent(with: .leftMouseUp, location: moved, modifierFlags: [], timestamp: 3, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 0)!
        XCTAssertTrue(canvas.canvasInput?.pointer(down, phase: "down") == true)
        XCTAssertTrue(window.firstResponder === externalEditor)
        s.presenter.apply(wireBatch([["op": "destroy", "id": Int(hudLabel.id)]]))
        waitForMainQueue()
        XCTAssertTrue(canvas.canvasInput?.pointer(drag, phase: "move") == true)
        XCTAssertTrue(canvas.canvasInput?.pointer(up, phase: "up") == true)
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" }, "removing an unfocused HUD child must not blur an active canvas drag")
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "pointer" }.compactMap { $0["phase"] as? String }, ["down", "move", "up"])

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        let wDown = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 4, windowNumber: window.windowNumber, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13)!
        let shiftDown = NSEvent.keyEvent(with: .flagsChanged, location: .zero, modifierFlags: [.shift, NSEvent.ModifierFlags(rawValue: UInt(NX_DEVICELSHIFTKEYMASK))], timestamp: 5, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 56)!
        window.sendEvent(wDown)
        window.sendEvent(shiftDown)
        XCTAssertTrue(jump.control("down", id: 7, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(jump.controlKey("Space", down: true))
        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        waitForMainQueue()
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" }, "held pointer control stays alive under external editor focus")
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" && $0["code"] as? String == "KeyW" }.compactMap { $0["down"] as? Bool }, [true, false], "held key is released when focus leaves even while a pointer control is held")
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" && $0["code"] as? String == "ShiftLeft" }.compactMap { $0["down"] as? Bool }, [true, false], "held modifier is released when focus leaves even while a pointer control is held")
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "control" && $0["id"] as? Int == NodeView.spaceContact && $0["phase"] as? String == "cancel" }, "keyboard control contact cancels when focus leaves")
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "control" && $0["id"] as? Int == 7 && $0["phase"] as? String == "cancel" }, "pointer control contact is not cancelled")
        XCTAssertTrue(jump.control("up", id: 7, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "control" && $0["id"] as? Int == 7 && $0["phase"] as? String == "up" })
        withExtendedLifetime(window) {}
    }

    func testReentrantControlDownCancelAndReleaseKeyboardSafety() throws {
        let (s, canvas, jump) = fixture(); defer { onControlEvent = nil; controlInputStatus = 0; s.destroy() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 320, height: 220), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = s.presenter.viewport
        let externalEditor = NSTextView(frame: NSRect(x: 210, y: 0, width: 100, height: 40))
        s.presenter.root.addSubview(externalEditor)
        let externalButton = NSButton(title: "Ext", target: nil, action: nil)
        externalButton.frame = NSRect(x: 210, y: 50, width: 80, height: 30)
        s.presenter.root.addSubview(externalButton)

        XCTAssertTrue(window.makeFirstResponder(canvas))
        XCTAssertTrue(window.makeFirstResponder(externalButton))
        var deliveredIds: [(UInt32, String)] = []
        controlEvents = []
        onControlEvent = { sid, event in
            deliveredIds.append((sid, event["t"] as? String ?? ""))
            if sid == 1, event["t"] as? String == "blur" {
                s.surfaceHost.destroy(view: canvas.id)
                let next = CanvasesHost.Entry(view: canvas, name: "world2", values: Data("[]".utf8))
                next.id = 2; next.wantsInput = true; next.module = s.surfaceHost.modules[""]
                s.surfaceHost.entries[canvas.id] = next
                canvas.canvasInput = CanvasInputHost(view: canvas)
            }
        }
        XCTAssertFalse(jump.control("down", id: 1, point: CGPoint(x: 10, y: 10)), "control down aborts when pending blur replaces its surface")
        XCTAssertFalse(deliveredIds.contains { $0.1 == "control" }, "neither destroyed nor replacement surface receives the interrupted control down")
        XCTAssertTrue(window.firstResponder === externalButton, "aborted control down does not steal focus from the external responder")

        onControlEvent = nil
        controlInputStatus = 1
        XCTAssertFalse(jump.control("down", id: 9, point: CGPoint(x: 10, y: 10)))
        XCTAssertFalse(s.surfaceHost.hasPointerControls(on: canvas.id), "refused control down rolls back pointer control registration")
        controlInputStatus = 0

        onControlEvent = nil
        XCTAssertTrue(window.makeFirstResponder(canvas))
        XCTAssertTrue(jump.control("down", id: 1, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(jump.control("down", id: 2, point: CGPoint(x: 12, y: 10)))
        var cancelledContacts: [Int] = []
        onControlEvent = { _, event in
            if event["t"] as? String == "control", event["phase"] as? String == "cancel", let cid = event["id"] as? Int {
                cancelledContacts.append(cid)
                if cancelledContacts.count == 1 { canvas.canvasInput?.blur() }
            }
        }
        s.surfaceHost.cancelControls(of: jump.id)
        XCTAssertEqual(cancelledContacts.sorted(), [1, 2], "re-entrant blur during cancelControls(of:) cancels each contact once")

        onControlEvent = nil
        XCTAssertTrue(window.makeFirstResponder(canvas))
        let aDown = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 1, windowNumber: window.windowNumber, context: nil, characters: "a", charactersIgnoringModifiers: "a", isARepeat: false, keyCode: 0)!
        let wDown = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 2, windowNumber: window.windowNumber, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13)!
        window.sendEvent(aDown)
        window.sendEvent(wDown)
        XCTAssertTrue(jump.control("down", id: 3, point: CGPoint(x: 10, y: 10)))
        var replacementKeys: [String] = []
        onControlEvent = { sid, event in
            if sid == 3, event["t"] as? String == "key", let code = event["code"] as? String {
                replacementKeys.append(code)
            }
            if sid == 2, event["t"] as? String == "key", event["code"] as? String == "KeyA", event["down"] as? Bool == false {
                s.surfaceHost.destroy(view: canvas.id)
                let next = CanvasesHost.Entry(view: canvas, name: "world3", values: Data("[]".utf8))
                next.id = 3; next.wantsInput = true; next.module = s.surfaceHost.modules[""]
                s.surfaceHost.entries[canvas.id] = next
                canvas.canvasInput = CanvasInputHost(view: canvas)
            }
        }
        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        waitForMainQueue()
        XCTAssertTrue(replacementKeys.isEmpty, "a replacement surface mounted during releaseKeyboard receives no stale key releases")
        withExtendedLifetime(window) {}
    }

    func testNestedCanvasRemovalInlineKeyViewAndSameTurnPointerUp() throws {
        let (s, canvas, jump) = fixture(); defer { s.destroy() }
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 320, height: 220), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = s.presenter.viewport
        var above: NSView? = canvas.superview
        while let v = above, v !== s.presenter.viewport { v.frame = s.presenter.viewport.bounds; above = v.superview }
        let externalEditor = NSTextView(frame: NSRect(x: 210, y: 0, width: 100, height: 40))
        s.presenter.root.addSubview(externalEditor)

        let hudGroup = NodeView(id: 199, kind: "row", presenter: s.presenter)
        hudGroup.frame = NSRect(x: 10, y: 110, width: 80, height: 80)
        canvas.addSubview(hudGroup); s.presenter.views[199] = hudGroup
        let innerCanvas = NodeView(id: 200, kind: "canvas", presenter: s.presenter)
        innerCanvas.frame = NSRect(x: 0, y: 0, width: 80, height: 80)
        hudGroup.addSubview(innerCanvas); s.presenter.views[200] = innerCanvas
        let innerChild = NodeView(id: 201, kind: "button", presenter: s.presenter)
        innerChild.props["action"] = "shoot"; innerChild.frame = NSRect(x: 0, y: 0, width: 40, height: 40)
        innerCanvas.addSubview(innerChild); s.presenter.views[201] = innerChild
        let innerEntry = CanvasesHost.Entry(view: innerCanvas, name: "nested", values: Data("[]".utf8))
        innerEntry.id = 2; innerEntry.wantsInput = true; innerEntry.module = s.surfaceHost.modules[""]
        s.surfaceHost.entries[200] = innerEntry
        innerCanvas.canvasInput = CanvasInputHost(view: innerCanvas)

        XCTAssertTrue(window.makeFirstResponder(innerChild))
        waitForMainQueue()
        var outerEvents: [[String: Any]] = []
        onControlEvent = { sid, event in if sid == 1 { outerEvents.append(event) } }
        defer { onControlEvent = nil }
        s.presenter.mouseChain.keepingFocus = true
        let start = canvas.convert(NSPoint(x: 150, y: 150), to: nil)
        let moved = canvas.convert(NSPoint(x: 170, y: 150), to: nil)
        let down = NSEvent.mouseEvent(with: .leftMouseDown, location: start, modifierFlags: [], timestamp: 1, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        let drag = NSEvent.mouseEvent(with: .leftMouseDragged, location: moved, modifierFlags: [], timestamp: 2, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
        let up = NSEvent.mouseEvent(with: .leftMouseUp, location: moved, modifierFlags: [], timestamp: 3, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 0)!
        XCTAssertTrue(canvas.canvasInput?.pointer(down, phase: "down") == true)
        s.presenter.mouseChain.keepingFocus = false
        s.surfaceHost.destroy(view: 200)
        XCTAssertTrue(window.makeFirstResponder(nil))
        s.presenter.apply(wireBatch([["op": "destroy", "id": 201], ["op": "destroy", "id": 200], ["op": "destroy", "id": 199]]))
        waitForMainQueue()
        XCTAssertTrue(canvas.canvasInput?.pointer(drag, phase: "move") == true)
        XCTAssertTrue(canvas.canvasInput?.pointer(up, phase: "up") == true)
        XCTAssertFalse(outerEvents.contains { $0["t"] as? String == "blur" }, "destroying a nested canvas before its focused child resigns must not blur an unfocused outer canvas drag")
        XCTAssertEqual(outerEvents.filter { $0["t"] as? String == "pointer" }.compactMap { $0["phase"] as? String }, ["down", "move", "up"])
        onControlEvent = nil

        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        waitForMainQueue()
        controlEvents = []
        XCTAssertTrue(jump.control("down", id: 8, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(s.surfaceHost.pressedControlKey("Space", down: true))
        XCTAssertTrue(jump.control("up", id: 8, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(s.surfaceHost.pressedControlKey("Space", down: false))
        let spacePhases = controlEvents.filter { $0["t"] as? String == "control" && $0["id"] as? Int == NodeView.spaceContact }
            .compactMap { $0["phase"] as? String }
        XCTAssertEqual(spacePhases, ["down", "up"], "Space pressed under external focus completes up after the pointer control lifts")

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        let wDown = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 4, windowNumber: window.windowNumber, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13)!
        window.sendEvent(wDown)
        XCTAssertTrue(jump.control("down", id: 9, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        XCTAssertTrue(jump.control("up", id: 9, point: CGPoint(x: 10, y: 10)))
        waitForMainQueue()
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" }, "same-turn external focus plus pointer up reconciles without a full blur")
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" && $0["code"] as? String == "KeyW" }.compactMap { $0["down"] as? Bool }, [true, false])

        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        XCTAssertTrue(jump.control("down", id: 10, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        XCTAssertTrue(s.surfaceHost.pressedControlKey("Space", down: true))
        XCTAssertTrue(jump.control("up", id: 10, point: CGPoint(x: 10, y: 10)))
        XCTAssertTrue(s.surfaceHost.pressedControlKey("Space", down: false))
        waitForMainQueue()
        let sameTurnSpacePhases = controlEvents.filter { $0["t"] as? String == "control" && $0["id"] as? Int == NodeView.spaceContact }
            .compactMap { $0["phase"] as? String }
        XCTAssertEqual(sameTurnSpacePhases, ["down", "up"], "pressedControlKey reconciles pending blur before registering a new keyboard contact")

        s.presenter.apply(wireBatch([
            ["op": "create", "id": 106, "kind": "text"],
            ["op": "paragraph", "id": 106, "runs": [
                ["id": 107, "parent": 106, "paint": true, "props": ["text": "Help", "href": "/help"], "handlers": []]
            ]],
        ]))
        let paragraph = try XCTUnwrap(s.presenter.views[106])
        paragraph.frame = NSRect(x: 110, y: 10, width: 80, height: 24)
        canvas.addSubview(paragraph)
        let inlineLink = try XCTUnwrap(paragraph.syncInlineKeyViews().first)
        XCTAssertTrue(window.makeFirstResponder(canvas))
        controlEvents = []
        window.sendEvent(wDown)
        XCTAssertTrue(window.makeFirstResponder(inlineLink))
        waitForMainQueue()
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "blur" }, "focusing an inline HUD link inside the canvas keeps held keys")
        let wUp = NSEvent.keyEvent(with: .keyUp, location: .zero, modifierFlags: [], timestamp: 5, windowNumber: window.windowNumber, context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13)!
        window.sendEvent(wUp)
        XCTAssertEqual(controlEvents.filter { $0["t"] as? String == "key" && $0["code"] as? String == "KeyW" }.compactMap { $0["down"] as? Bool }, [true, false])
        let spaceDown = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 6, windowNumber: window.windowNumber, context: nil, characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: 49)!
        let spaceUp = NSEvent.keyEvent(with: .keyUp, location: .zero, modifierFlags: [], timestamp: 7, windowNumber: window.windowNumber, context: nil, characters: " ", charactersIgnoringModifiers: " ", isARepeat: false, keyCode: 49)!
        controlEvents = []
        window.sendEvent(spaceDown)
        window.sendEvent(spaceUp)
        XCTAssertFalse(controlEvents.contains { $0["t"] as? String == "key" && $0["code"] as? String == "Space" }, "Space on a focused inline HUD link does not forward to the canvas")
        controlEvents = []
        XCTAssertTrue(window.makeFirstResponder(externalEditor))
        waitForMainQueue()
        XCTAssertTrue(controlEvents.contains { $0["t"] as? String == "blur" }, "leaving an inline HUD link for external focus blurs the canvas")
        withExtendedLifetime(window) {}
    }
    #else
    func testAgentHoldDoesNotInjectMoveUntilPositionChanges() {
        let (s,_,button) = fixture(); defer { s.destroy() }
        let window=UIWindow(frame:CGRect(x:0,y:0,width:200,height:200)); window.addSubview(s.presenter.viewport)
        let agent=s.agentInstance; agent.contact=CGPoint(x:50,y:50); agent.canvasContact=button
        XCTAssertTrue(button.control("down",point:CGPoint(x:50,y:50)));controlEvents=[]
        let held = agent.canvasTap(["phase":"hold"]); XCTAssertNotNil(held); XCTAssertNil(held?["error"]);XCTAssertTrue(controlEvents.isEmpty)
        let moved = agent.canvasTap(["phase":"hold","dx":10.0]); XCTAssertNotNil(moved); XCTAssertNil(moved?["error"]);XCTAssertEqual(controlEvents.count,1)
        XCTAssertEqual(controlEvents.last?["phase"] as? String,"move")
        withExtendedLifetime(window) {}
    }
    /// A pinch reaches a canvas that takes raw input as two touch contacts, as a real one does (#659).
    func testAgentPinchOnAnInputCanvasIsTwoContacts() {
        let (s, canvas, button) = fixture(); defer { s.destroy() }
        let window=UIWindow(frame:CGRect(x:0,y:0,width:200,height:200)); window.addSubview(s.presenter.viewport); window.isHidden = false
        var above: UIView? = canvas.superview
        while let v = above, v !== window { v.frame = window.bounds; above = v.superview }
        button.frame = CGRect(x:0,y:0,width:60,height:60)
        controlEvents=[]
        let reply = s.agentInstance.canvasTap(["id":100,"pinch":2.0])
        XCTAssertNil(reply?["error"], "\(String(describing: reply))")
        XCTAssertEqual(reply?["pinch"] as? Double, 2)
        let pointers = controlEvents.filter { $0["t"] as? String == "pointer" }
        XCTAssertEqual(pointers.map { "\($0["phase"]!) \($0["id"]!)" }, ["down 1","down 2"] + Array(repeating: ["move 1","move 2"], count: 8).flatMap { $0 } + ["up 1","up 2"])
        XCTAssertTrue(pointers.allSatisfy { $0["kind"] as? String == "touch" })
        // Level about the middle, from 60 apart (0.3 of the canvas) to 120.
        let x = { (phase: String, id: Int) in pointers.last { $0["phase"] as? String == phase && $0["id"] as? Int == id }?["x"] as? Double }
        XCTAssertEqual(x("down", 1), 70); XCTAssertEqual(x("down", 2), 130)
        XCTAssertEqual(x("up", 1), 40); XCTAssertEqual(x("up", 2), 160)
        XCTAssertTrue(pointers.allSatisfy { $0["y"] as? Double == 100 })
        XCTAssertEqual(pointers.filter { $0["phase"] as? String == "move" && $0["id"] as? Int == 2 }.compactMap { $0["dx"] as? Double }.reduce(0, +), 30, accuracy: 0.001)
        // A finger on a control over the canvas is refused, and nothing is sent.
        button.frame = CGRect(x:0,y:0,width:100,height:200); controlEvents=[]
        XCTAssertNotNil(s.agentInstance.canvasTap(["id":100,"pinch":2.0])?["error"])
        XCTAssertTrue(controlEvents.isEmpty)
        withExtendedLifetime(window) {}
    }
    #endif
    func testImmutableControlBindingAndClearCancel() {
        let (s, canvas, button) = fixture()
        #if os(macOS)
        let window = NSWindow(contentRect:NSRect(x:0,y:0,width:200,height:200),styleMask:[.borderless],backing:.buffered,defer:false)
        window.contentView=s.presenter.viewport
        #else
        let window = UIWindow(frame:CGRect(x:0,y:0,width:200,height:200)); window.addSubview(s.presenter.viewport)
        #endif
        defer { s.destroy(); withExtendedLifetime(window) {} }
        controlEvents=[]
        XCTAssertTrue(button.control("down",id:7,point:CGPoint(x:10,y:20)))
        #if os(macOS)
        XCTAssertTrue(window.firstResponder === button)
        #else
        XCTAssertTrue(button.isFirstResponder)
        #endif
        button.props["action"]="light"
        XCTAssertTrue(button.control("up",id:7))
        XCTAssertEqual(controlEvents.last?["name"] as? String,"jump")
        XCTAssertTrue(button.control("down",id:8))
        button.applyProps(set:[:],clear:["action"])
        XCTAssertEqual(controlEvents.last?["phase"] as? String,"cancel")
        XCTAssertEqual(controlEvents.last?["name"] as? String,"light")
        button.props["action"]="jump"; XCTAssertTrue(button.control("down",id:9)); button.forget()
        XCTAssertEqual(controlEvents.last?["phase"] as? String,"cancel")
        s.presenter.autofocusProcessed.insert(ObjectIdentifier(button)); s.presenter.reset()
        XCTAssertTrue(s.presenter.autofocusProcessed.isEmpty)
        withExtendedLifetime(canvas) {}
    }
}
