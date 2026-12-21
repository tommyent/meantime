import AppKit
import Foundation
import Carbon
import ServiceManagement
import SwiftUI

final class RegressionLoginService {
    static let shared = RegressionLoginService()
    var status: SMAppService.Status = .notRegistered
    var fail = false
    var approvalNeeded = false
    func register() throws {
        if fail { throw CocoaError(.fileWriteNoPermission) }
        status = approvalNeeded ? .requiresApproval : .enabled
    }
    func unregister() throws {
        if fail { throw CocoaError(.fileWriteNoPermission) }
        status = .notRegistered
    }
}

enum RegressionHotKey {
    static var keys: Set<UInt32> = []
    static func register(_ code: UInt32, _ modifiers: UInt32, _ id: EventHotKeyID,
                         _ target: EventTargetRef?, _ options: OptionBits,
                         _ output: UnsafeMutablePointer<EventHotKeyRef?>?) -> OSStatus {
        precondition(options == OptionBits(kEventHotKeyExclusive), "Cross-process conflicts require exclusive registration")
        guard keys.insert(code).inserted else { return OSStatus(eventHotKeyExistsErr) }
        output?.pointee = EventHotKeyRef(bitPattern: Int(code) + 1)
        return noErr
    }
    @discardableResult static func unregister(_ ref: EventHotKeyRef) -> OSStatus {
        keys.remove(UInt32(Int(bitPattern: ref) - 1))
        return noErr
    }
}

@MainActor
func checkSubmissionRecovery(_ scenario: String) async throws {
    let model = AppModel()
    model.live.clientId = 1
    model.live.projectId = 10
    model.live.accumulated = 600
    model.idleMinutes = 0
    model.persist()
    if scenario == "save-after-post" {
        RegressionNetwork.configure(delay: 0.2)
        let submission = Task { await model.push() }
        while RegressionNetwork.paths.isEmpty { await Task.yield() }
        let snapshot = AppSupport.dir.appendingPathComponent("before-success.json")
        try FileManager.default.moveItem(at: AppSupport.stateURL, to: snapshot)
        try FileManager.default.createDirectory(at: AppSupport.stateURL, withIntermediateDirectories: false)
        await submission.value
        precondition(model.live.accumulated == 0 && model.pushLog.last?.entryId == 999)
        precondition(model.persistenceError?.contains("999") == true,
                     "The failed local save must identify the entry Freshbos already saved")
        precondition(model.canPush() != nil, "A failed saved-entry write must block all further pushes")
        precondition(!model.prepareToQuit(), "Quit must be refused while the saved entry cannot be persisted")
        try FileManager.default.moveItem(at: AppSupport.stateURL, to: AppSupport.dir.appendingPathComponent("post-save-blocker"))
        try FileManager.default.moveItem(at: snapshot, to: AppSupport.stateURL)
        let restarted = AppModel()
        precondition(restarted.live.accumulated == 600 && restarted.canPush() != nil,
                     "Even a crash must restore a guarded timer, never ordinarily pushable time")
        model.persist()
        precondition(model.persistenceError == nil && AppSupport.loadState()?.live.accumulated == 0)
        precondition(model.prepareToQuit(), "Quit must succeed after the retry saves")
        print("PASS: saved entry plus failed disk write blocks retry; pre-POST marker survives crash; retry save clears the clock durably")
    } else {
        RegressionNetwork.configure(loseResponse: true)
        await model.push()
        precondition(RegressionNetwork.paths.count == 1 && model.live.accumulated == 600)
        precondition(model.live.pushUncertain == true && model.pushError == URLError(.networkConnectionLost).localizedDescription,
                     "A lost response must leave the uncertainty warning and show only the network error as detail")
        await model.push()
        precondition(RegressionNetwork.paths.count == 1, "Push must require explicit reconciliation before another POST")
        precondition(model.pushError?.contains("Check Freshbos") == true)
        let restarted = AppModel()
        await restarted.push()
        precondition(RegressionNetwork.paths.count == 1, "The ambiguous-write guard must survive relaunch")
        RegressionNetwork.configure()
        await restarted.push(confirmedUncertain: true)
        precondition(RegressionNetwork.paths.count == 1 && restarted.live.accumulated == 0,
                     "Only explicit reconciliation permits another POST")
        print("PASS: accepted POST with lost response retains time and requires confirmation across relaunch")
    }
}

@MainActor
func checkAuditFindings() async throws {
    let model = AppModel()
    model.idleMinutes = 0
    model.live.clientId = 1; model.live.projectId = 10; model.live.accumulated = 600
    model.persist()

    for status in [500, 503, 408] {
        RegressionNetwork.configure(status: status)
        await model.push()
        precondition(model.live.pushUncertain == true && model.pushError == "Freshbos returned HTTP \(status).")
        await model.push()
        precondition(RegressionNetwork.paths.count == 1)
        model.live.pushUncertain = nil
        model.persist()
    }
    print("PASS: 5xx and request-timeout responses retain a durable confirmation guard; no automatic or ordinary manual retry")

    var deleted = TimerDraft(); deleted.note = "Undo me"; deleted.accumulated = 900
    model.timers.append(deleted)
    model.removeTimer(deleted)
    let undoMessage = model.undoMessage
    RegressionNetwork.configure(duration: 540)
    await model.push()
    precondition(model.billingNotice?.contains("0:09:00") == true && model.billingNotice?.contains("0:10:00") == true)
    precondition(model.canUndo && model.undoMessage == undoMessage)
    model.undo()
    precondition(model.timers.contains { $0.id == deleted.id && $0.accumulated == 900 })
    print("PASS: billing mismatch remains visible while the original deletion Undo still restores its timer")

    model.catalog = Catalog(clients: [FBClient(id: 1, organization: "Acme")],
                            projects: [FBProject(id: 10, title: "Site", clientId: 1)], pulledAt: Date())
    precondition(model.selectionLabel(for: model.live) == "Acme › Site")
    model.live.projectId = 999
    precondition(model.pairLabel(for: model.live) == nil && model.selectionLabel(for: model.live).contains("project 999"))
    model.live.clientId = nil; model.live.projectId = nil
    precondition(model.selectionLabel(for: model.live).isEmpty)
    print("PASS: known, missing, and blank project selections have accurate labels")

    model.live.note = "Keep my draft"; model.live.accumulated = 1234
    try AppSupport.saveCatalog(model.catalog)
    try model.logOut()
    for key in ["token", "businessName", "catalogReady"] {
        precondition(Secrets.read(account: key) == nil, "Disconnect must clear \(key)")
    }
    precondition(Secrets.read(account: "server") == "https://books.example.com", "Disconnect keeps the address for reconnecting")
    precondition(model.catalog.clients.isEmpty && AppSupport.loadCatalog().projects.isEmpty)
    precondition(model.live.note == "Keep my draft" && model.live.accumulated == 1234)
    try Secrets.update(["token": "fbos_second"])
    model.loggedIn = true
    RegressionNetwork.configure(); RegressionNetwork.catalogFailure = true
    await model.pull()
    model.live.clientId = 1; model.live.projectId = 10
    precondition(model.pullError != nil && model.canPush()?.contains("Pull") == true)
    let beforePush = RegressionNetwork.paths.count
    await model.push()
    precondition(RegressionNetwork.paths.count == beforePush)
    RegressionNetwork.configure(); RegressionNetwork.emptyClients = true
    await model.pull()
    precondition(model.pullError == nil && model.catalog.clients.isEmpty && model.catalog.projects.count == 1)
    precondition(RegressionNetwork.paths == ["/api/resources/clients", "/api/resources/projects", "/api/resources/services"])
    precondition(RegressionNetwork.authorizations.allSatisfy { $0 == "Bearer fbos_second" } && Secrets.read(account: "catalogReady") == "true")
    print("PASS: disconnect clears token/business/catalog, keeps the address and time/notes; failed Pull blocks Push; an empty client list still pulls")

    for enabled in [false, true] {
        let service = RegressionLoginService.shared
        service.status = enabled ? .enabled : .notRegistered
        service.fail = true
        model.setLaunchAtLogin(!enabled)
        precondition(model.launchAtLogin == enabled && model.loginItemError != nil)
        service.fail = false
        model.setLaunchAtLogin(!enabled)
        precondition(model.launchAtLogin != enabled && model.loginItemError == nil)
    }
    RegressionLoginService.shared.approvalNeeded = true
    model.setLaunchAtLogin(true)
    precondition(!model.launchAtLogin && model.loginItemError?.contains("approval") == true)
    RegressionLoginService.shared.status = .enabled
    model.refreshLoginItem()
    precondition(model.launchAtLogin)
    print("PASS: login-item errors and approval status read back actual state; external changes refresh the toggle")

    let shortcut = HotKey()
    let rival = HotKey()
    try shortcut.register(keyCode: 100, modifiers: HotKey.cmd)
    try rival.register(keyCode: 101, modifiers: HotKey.cmd)
    do {
        try shortcut.register(keyCode: 101, modifiers: HotKey.cmd)
        preconditionFailure("A conflicting shortcut must fail visibly")
    } catch { precondition(error.localizedDescription.contains("previous shortcut")) }
    precondition(RegressionHotKey.keys == [100, 101], "Both the previous shortcut and its rival must remain registered")
    try shortcut.register(keyCode: 102, modifiers: HotKey.cmd)
    precondition(RegressionHotKey.keys == [101, 102])
    shortcut.unregister(); rival.unregister()
    for key in [" ", "Space", "SPACE"] {
        precondition(HotKey.label(modifiers: HotKey.cmd, key: key) == "⌘Space")
    }
    model.shortcuts[.toggle] = KeyCombo(code: 49, modifiers: HotKey.cmd, label: "⌘Space")
    model.shortcuts[.panel] = KeyCombo(code: 49, modifiers: HotKey.cmd | HotKey.option, label: "⌥⌘Space")
    model.persist()
    precondition(AppModel().shortcuts[.toggle]?.label == "⌘Space")
    precondition(AppModel().shortcuts[.panel]?.label == "⌥⌘Space")
    model.shortcuts[.panel] = nil
    model.persist()
    precondition(AppModel().shortcuts[.panel] == nil, "A cleared shortcut must stay cleared after relaunch")
    let oldDefault = KeyCombo(code: 0x2E, modifiers: HotKey.control | HotKey.option | HotKey.cmd, label: "⌃⌥⌘M")
    model.shortcuts[.toggle] = oldDefault
    model.persist()
    precondition(AppModel().shortcuts[.toggle] == oldDefault, "⌃⌥⌘M recorded in this version must survive relaunch")
    var written050 = AppSupport.loadState()!
    (written050.panelKeyCode, written050.panelKeyModifiers, written050.panelKeyLabel) = (nil, nil, nil)
    try AppSupport.saveState(written050)
    precondition(AppModel().shortcuts[.toggle] == nil, "0.5.0's saved default ⌃⌥⌘M must be dropped")
    model.shortcuts = [.toggle: KeyCombo(code: 49, modifiers: HotKey.cmd, label: "⌘Space")]
    model.persist()
    print("PASS: shortcut conflict preserves the working registration; success replaces it; both shortcuts survive relaunch; Clear sticks; ⌃⌥⌘M dropped only from 0.5.0 files")

    let first = Data("first damaged timer".utf8), second = Data("second damaged timer".utf8)
    let oldRecovery = AppSupport.dir.appendingPathComponent("state.json.corrupt")
    try first.write(to: oldRecovery)
    try first.write(to: AppSupport.stateURL)
    precondition(AppSupport.loadState() == nil && AppSupport.stateLoadError == nil)
    try second.write(to: AppSupport.stateURL)
    precondition(AppSupport.loadState() == nil && AppSupport.stateLoadError == nil)
    let copies = try FileManager.default.contentsOfDirectory(at: AppSupport.dir, includingPropertiesForKeys: nil)
        .filter { $0.lastPathComponent.hasPrefix("state.json.corrupt-") }
    let contents = try copies.map { try Data(contentsOf: $0) }
    let originalRecovery = try Data(contentsOf: oldRecovery)
    precondition(contents.contains(first) && contents.contains(second) && originalRecovery == first)
    try second.write(to: AppSupport.stateURL)
    setenv("MEANTIME_FAIL_QUARANTINE", "1", 1)
    let blocked = AppModel()
    precondition(blocked.stateRecoveryBlocked && blocked.persistenceError != nil)
    precondition(!blocked.persist() && blocked.prepareToQuit(), "An untouched unreadable file must allow a safe quit and relaunch")
    let preserved = try Data(contentsOf: AppSupport.stateURL)
    precondition(preserved == second, "A failed quarantine must never overwrite the original")
    unsetenv("MEANTIME_FAIL_QUARANTINE")
    precondition(AppSupport.loadState() == nil && AppSupport.stateLoadError == nil)
    print("PASS: repeated corrupt saves keep every recovery copy; a failed quarantine blocks writes and allows a safe relaunch")

    try Secrets.update(auth.mapValues { Optional($0) })
    let clean = AppModel()
    clean.idleMinutes = 0
    clean.persist()
}

/// Main-window presentation glue: the bindings the views use, exercised through the same code.
@MainActor
func checkWindowRedesign() async throws {
    try Secrets.update(["catalogReady": "true"])
    let model = AppModel()
    model.idleMinutes = 0
    model.loggedIn = true
    model.catalog = Catalog(clients: [FBClient(id: 1, organization: "Acme"), FBClient(id: 2, organization: "Globex")],
                            projects: [FBProject(id: 10, title: "Site", clientId: 1), FBProject(id: 11, title: "Site", clientId: 1),
                                       FBProject(id: 12, title: "Blog", clientId: 1), FBProject(id: 20, title: "Site", clientId: 2)],
                            pulledAt: Date())
    var a = TimerDraft(); a.clientId = 1; a.projectId = 12; a.accumulated = 600
    var b = TimerDraft(); b.clientId = 2; b.projectId = 20; b.accumulated = 300
    model.timers = [a, b]; model.currentId = a.id; model.now = Date(); model.syncEditFromLive()
    model.persist()

    precondition(!model.selectProject(completion: "Acme › Site") && model.live.projectId == 12,
                 "an ambiguous label must select nothing")
    precondition(model.selectProject(completion: "Acme › Site (#11)") && model.live.clientId == 1 && model.live.projectId == 11)
    precondition(AppSupport.loadState()?.live.projectId == 11, "a picked project is saved")
    precondition(model.selectProject(completion: "Acme › Site (#10)") && model.live.projectId == 10)
    precondition(model.selectProject(completion: "Globex › Site") && model.live.clientId == 2 && model.live.projectId == 20)
    precondition(!model.selectProject(completion: "Glob") && model.live.projectId == 20, "partial text selects nothing")
    model.live.clientId = 1; model.live.projectId = 12
    print("PASS: a picked project suggestion selects exactly one client/project pair, including same-titled projects under one client")

    model.play()
    let selection = model.timerSelection
    selection.wrappedValue = nil
    selection.wrappedValue = UUID()
    precondition(model.currentId == a.id && model.live.isRunning, "deselection and unknown rows change nothing")
    model.pushing = true
    selection.wrappedValue = b.id
    precondition(model.currentId == a.id, "selection is ignored mid-push")
    model.pushing = false
    selection.wrappedValue = b.id
    precondition(model.currentId == b.id && selection.wrappedValue == b.id && !model.live.isRunning, "a selected row becomes current, paused")
    precondition(!model.timers.contains(where: \.isRunning) && model.timers.first { $0.id == a.id }!.accumulated >= 600,
                 "the running timer is paused with its time, never left running")
    precondition(AppSupport.loadState()?.live.id == b.id)
    print("PASS: list selection switches only through switchTo: the running timer pauses; deselection, unknown rows and mid-push clicks are ignored")

    let note = (1...25).map { "Line \($0)\twith a tab — café ✓" }.joined(separator: "\n") + "\n\n  trailing spaces  \n"
    model.noteBinding.wrappedValue = note
    precondition(model.live.note == note && AppSupport.loadState()?.live.note == note, "every notes edit saves")
    precondition(AppModel().live.note == note, "notes survive relaunch unchanged")
    RegressionNetwork.configure()
    await model.push()
    precondition(model.pushError == nil && RegressionNetwork.pushedNote == note, "Push sends the notes unchanged")
    print("PASS: the notes editor's binding saves every edit; 25 lines survive relaunch and Push sends them unchanged")

}

/// Opening the window, a Pull or a timer switch writes the label into the client/project field;
/// that must never re-select a project. Here project 20 moved to Globex while Acme has its own "Site".
@MainActor
func checkFieldNeverReselects() async throws {
    let model = AppModel()
    model.idleMinutes = 0
    model.catalog = Catalog(clients: [FBClient(id: 1, organization: "Acme"), FBClient(id: 2, organization: "Globex")],
                            projects: [FBProject(id: 10, title: "Site", clientId: 1), FBProject(id: 20, title: "Site", clientId: 2)],
                            pulledAt: Date())
    var stale = TimerDraft(); stale.clientId = 1; stale.projectId = 20; stale.accumulated = 600
    model.timers = [stale]; model.currentId = stale.id; model.now = Date(); model.syncEditFromLive()
    model.persist()
    precondition(model.pairLabel(for: model.live) == "Acme › Site" && projectPair(forCompletion: "Acme › Site", in: model.catalog) != nil,
                 "the fixture's label must name a different, selectable pair, or this check proves nothing")
    let host = NSHostingView(rootView: MainView().environmentObject(model))
    host.frame = NSRect(x: 0, y: 0, width: 480, height: 560)
    let window = NSWindow(contentRect: host.frame, styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentView = host
    for step in 0..<6 {
        if step == 3 { model.catalog.pulledAt = Date() }  // a Pull rewrites the field too
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(nanoseconds: 100_000_000)
    }
    precondition(model.live.clientId == 1 && model.live.projectId == 20 && AppSupport.loadState()?.live.projectId == 20,
                 "the field's own label writes must not change the timer's project")
    window.contentView = nil
    window.close()
    print("PASS: showing or refreshing the client/project field never re-selects a timer's project")
}

@MainActor
func checkUncertainPushNotice() async throws {
    let model = AppModel()
    model.idleMinutes = 0
    model.catalog.pulledAt = Date()
    var timer = TimerDraft()
    timer.clientId = 1
    timer.projectId = 10
    timer.accumulated = 900
    model.timers = [timer]
    model.currentId = timer.id
    model.syncEditFromLive()
    precondition(model.canPush() == nil)

    _ = NSApplication.shared
    let appearance = NSAppearance(named: .aqua)!
    let host = NSHostingView(rootView: MainView().environmentObject(model)
        .tint(.blue).background(Color(nsColor: .windowBackgroundColor)).environment(\.colorScheme, .light))
    host.frame = NSRect(x: 0, y: 0, width: 480, height: 560)
    let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.appearance = appearance
    window.contentView = host
    defer {
        window.contentView = nil
        window.close()
    }

    func showsAmberNotice() async throws -> Bool {
        try await Task.sleep(for: .milliseconds(100))
        precondition(!window.isVisible)
        host.layoutSubtreeIfNeeded()
        let bitmap = host.bitmapImageRepForCachingDisplay(in: host.bounds)!
        appearance.performAsCurrentDrawingAppearance {
            host.display()
            host.cacheDisplay(in: host.bounds, to: bitmap)
        }
        // The fixture has no idle or short-duration warning, so orange belongs to the uncertain notice.
        for y in 0..<bitmap.pixelsHigh {
            for x in 0..<bitmap.pixelsWide {
                guard let color = bitmap.colorAt(x: x, y: y)?.usingColorSpace(.deviceRGB) else { continue }
                if color.redComponent - color.greenComponent > 0.12 &&
                   color.greenComponent - color.blueComponent > 0.20 { return true }
            }
        }
        return false
    }

    RegressionNetwork.configure(delay: 2)
    let submission = Task { await model.push() }
    let deadline = ContinuousClock.now + .seconds(5)
    while RegressionNetwork.paths.isEmpty && ContinuousClock.now < deadline {
        try await Task.sleep(for: .milliseconds(10))
    }
    precondition(model.pushing && model.live.pushUncertain == true &&
                 RegressionNetwork.paths.first == "/api/resources/timeEntries")
    let shownDuringPush = try await showsAmberNotice()
    precondition(model.pushing, "The capture must happen before the push finishes")
    precondition(!shownDuringPush, "MainView shows the amber uncertain-push notice while pushing")

    await submission.value
    precondition(model.pushError == nil && model.live.accumulated == 0 && model.pushLog.last?.entryId == 999)
    precondition(model.billingNotice != nil, "The stub saves 600 of the 900 seconds requested")
    let shownAfterSuccess = try await showsAmberNotice()
    precondition(!shownAfterSuccess, "MainView shows the amber uncertain-push notice after a successful push")

    model.live.accumulated = 900
    model.syncEditFromLive()
    RegressionNetwork.configure(status: 503)
    await model.push()
    let shownAfterFailure = try await showsAmberNotice()
    precondition(shownAfterFailure, "The offscreen check must detect the amber notice after an uncertain push")
    print("PASS: MainView hides the amber notice during a push and after success, and shows it after an uncertain response")
}

final class RegressionWindow: NSWindow {
    var presented = false
    var testVisible = true
    var testSheet: NSWindow?
    override var isVisible: Bool { testVisible }
    override var attachedSheet: NSWindow? { testSheet }
}

/// ⌘↩ is the one key that pushes; Return, Shift-Return and Enter without ⌘ never do.
@MainActor
func checkPushShortcut() async throws {
    try Secrets.update(["catalogReady": "true"])
    let model = AppModel()
    model.idleMinutes = 0
    model.loggedIn = true
    var pushable = TimerDraft(); pushable.clientId = 1; pushable.projectId = 10; pushable.accumulated = 900
    model.timers = [pushable]; model.currentId = pushable.id; model.now = Date(); model.syncEditFromLive()
    precondition(model.canPush() == nil, "the fixture must be pushable, or this check proves nothing")
    let host = NSHostingView(rootView: MainView().environmentObject(model))
    host.frame = NSRect(x: 0, y: 0, width: 480, height: 560)
    let window = NSWindow(contentRect: host.frame, styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentView = host
    for _ in 0..<3 {
        host.layoutSubtreeIfNeeded()
        try await Task.sleep(nanoseconds: 100_000_000)
    }
    @MainActor func key(_ characters: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags) -> NSEvent {
        NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0,
                         windowNumber: window.windowNumber, context: nil, characters: characters,
                         charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code)!
    }
    RegressionNetwork.configure()
    for flags: NSEvent.ModifierFlags in [[], .shift, .option, .control] {
        for event in [key("\r", 36, flags), key("\u{3}", 76, flags)] {  // Return, keypad Enter
            _ = window.performKeyEquivalent(with: event)
            window.sendEvent(event)
        }
    }
    try await Task.sleep(nanoseconds: 300_000_000)
    precondition(!RegressionNetwork.paths.contains { $0 == "/api/resources/timeEntries" } && !model.pushing,
                 "Return, Shift-Return and Enter without ⌘ must not push")
    precondition(window.performKeyEquivalent(with: key("\r", 36, .command)), "⌘↩ must reach Push")
    while model.pushing || RegressionNetwork.paths.isEmpty { try await Task.sleep(nanoseconds: 50_000_000) }
    precondition(RegressionNetwork.paths.filter { $0 == "/api/resources/timeEntries" }.count == 1 && model.pushError == nil,
                 "⌘↩ pushes exactly once")

    for uncertain in [false, true] {
        RegressionNetwork.configure(duration: uncertain ? 900 : 60, delay: 0.2)
        model.live.accumulated = uncertain ? 900 : 40
        model.live.pushUncertain = uncertain
        model.syncEditFromLive()
        host.layoutSubtreeIfNeeded()
        precondition(window.performKeyEquivalent(with: key("\r", 36, .command)))
        try await Task.sleep(nanoseconds: 400_000_000)
        precondition(window.attachedSheet != nil && RegressionNetwork.paths.isEmpty, "the window must ask first")
        await model.push(confirmedUncertain: uncertain)
        try await Task.sleep(nanoseconds: 400_000_000)
        precondition(RegressionNetwork.paths == ["/api/resources/timeEntries"] && model.pushError == nil)
        precondition(window.attachedSheet == nil, "a push from another view must close the window's question")
        print("PASS: pushing the same timer dismisses the \(uncertain ? "uncertain" : "short") push confirmation")
    }
    window.contentView = nil
    window.close()
    print("PASS: ⌘↩ pushes once from the window; Return, Shift-Return and Enter without ⌘ never push")

    // Panel presentation: offscreen layout and ⌘↩ push work identically without a window toolbar.
    var panelPushable = TimerDraft(); panelPushable.clientId = 1; panelPushable.projectId = 10; panelPushable.accumulated = 900
    model.timers = [panelPushable]; model.currentId = panelPushable.id; model.now = Date(); model.syncEditFromLive()
    precondition(model.canPush() == nil, "panel fixture must be pushable")
    let panelHost = NSHostingView(
        rootView: MainView(
            presentation: .panel(onOpenWindow: {}, onOpenSettings: {}, onClose: {})
        ).environmentObject(model)
    )
    panelHost.frame = NSRect(x: 0, y: 0, width: 480, height: 560)
    let panelWindow = NSWindow(contentRect: panelHost.frame, styleMask: [.borderless], backing: .buffered, defer: false)
    panelWindow.isReleasedWhenClosed = false
    panelWindow.contentView = panelHost
    for _ in 0..<3 {
        panelHost.layoutSubtreeIfNeeded()
        try await Task.sleep(nanoseconds: 100_000_000)
    }
    @MainActor func panelKey(_ characters: String, _ code: UInt16, _ flags: NSEvent.ModifierFlags) -> NSEvent {
        NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags, timestamp: 0,
                         windowNumber: panelWindow.windowNumber, context: nil, characters: characters,
                         charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code)!
    }
    RegressionNetwork.configure()
    for flags: NSEvent.ModifierFlags in [[], .shift, .option, .control] {
        for event in [panelKey("\r", 36, flags), panelKey("\u{3}", 76, flags)] {
            _ = panelWindow.performKeyEquivalent(with: event)
            panelWindow.sendEvent(event)
        }
    }
    try await Task.sleep(nanoseconds: 300_000_000)
    precondition(!RegressionNetwork.paths.contains { $0 == "/api/resources/timeEntries" } && !model.pushing,
                 "Return without ⌘ must not push from the panel")
    precondition(panelWindow.performKeyEquivalent(with: panelKey("\r", 36, .command)), "⌘↩ must reach Push in the panel")
    while model.pushing || RegressionNetwork.paths.isEmpty { try await Task.sleep(nanoseconds: 50_000_000) }
    precondition(RegressionNetwork.paths.filter { $0 == "/api/resources/timeEntries" }.count == 1 && model.pushError == nil,
                 "⌘↩ pushes exactly once from the panel")
    print("PASS: panel MainView renders offscreen at 480×560 and ⌘↩ pushes once; plain Return never pushes")

    let delegate = AppDelegate()
    let full = RegressionWindow()
    delegate.window = full
    delegate.showPanel()
    precondition(!full.presented, "a window without a sheet must allow the panel")
    full.testSheet = NSWindow()
    for visible in [true, false] {
        full.presented = false
        full.testVisible = visible
        delegate.showPanel()
        print("\(full.presented ? "PASS" : "FAIL"): opening the panel with a sheet in the \(visible ? "visible" : "minimized or hidden") window presents that window")
        precondition(full.presented, "a window with a sheet must be presented instead of the panel")
    }

    RegressionNetwork.configure()
    for uncertain in [false, true] {
        var timer = panelPushable
        timer.accumulated = 40
        timer.pushUncertain = uncertain
        model.timers = [timer]
        model.currentId = timer.id
        model.syncEditFromLive()
        panelHost.layoutSubtreeIfNeeded()
        precondition(panelWindow.performKeyEquivalent(with: panelKey("\r", 36, .command)))
        try await Task.sleep(nanoseconds: 400_000_000)
        precondition(panelWindow.attachedSheet != nil && RegressionNetwork.paths.isEmpty, "the push must ask first")
        model.newTimer()
        try await Task.sleep(nanoseconds: 400_000_000)
        let dismissed = panelWindow.attachedSheet == nil && RegressionNetwork.paths.isEmpty && !model.pushing
        print("\(dismissed ? "PASS" : "FAIL"): switching timers dismisses the \(uncertain ? "uncertain" : "short") push confirmation without submitting")
        precondition(dismissed)
    }
    panelWindow.contentView = nil
    panelWindow.close()
}
