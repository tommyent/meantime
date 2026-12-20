import AppKit
import Combine
import Foundation
import Network

// One sequential regression check; compiled with the production sources by check.py.
enum RegressionNetwork {
    static let lock = NSLock()
    static var status = 200
    static var duration: Int? = 600
    static var delay = 0.01
    static var unauthorized = 0
    static var authenticated = true
    static var requests: [String] = []
    static var authorizations: [String] = []
    static var loseResponse = false
    static var emptyClients = false
    static var catalogFailure = false
    static var pushedNote: String?
    static var pushedStartedAt: String?
    static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [RegressionProtocol.self]
        return URLSession(configuration: configuration)
    }()

    static func configure(status: Int = 200, duration: Int? = 600, delay: Double = 0.01, unauthorized: Int = 0,
                          loseResponse: Bool = false) {
        lock.lock(); defer { lock.unlock() }
        self.status = status; self.duration = duration; self.delay = delay
        self.unauthorized = unauthorized; requests = []; authorizations = []
        self.loseResponse = loseResponse
        emptyClients = false; catalogFailure = false; authenticated = true
    }

    static func response(_ request: URLRequest) -> (Int, Data, Double) {
        lock.lock(); defer { lock.unlock() }
        let path = request.url!.path
        requests.append(path)
        authorizations.append(request.value(forHTTPHeaderField: "Authorization") ?? "")
        precondition(request.url!.scheme == "https" && ["books.example.com", "other.example.com"].contains(request.url!.host!),
                     "Only the configured Freshbos")
        if unauthorized > 0 {
            unauthorized -= 1
            return (401, Data(#"{"ok":false,"error":"unauthorized"}"#.utf8), delay)
        }
        if path == "/api/auth/session" {
            return (200, Data((authenticated ? #"{"authenticated":true,"business":{"name":"Test business"}}"# : #"{"authenticated":false}"#).utf8), delay)
        }
        if path == "/api/resources/clients" {
            return (catalogFailure ? 500 : 200, emptyClients ? Data(#"{"data":[]}"#.utf8) :
                        Data(#"{"data":[{"sourceId":"1","organization":"Test client","visibilityState":0}]}"#.utf8), delay)
        }
        if path == "/api/resources/projects" {
            return (200, Data(#"{"data":[{"sourceId":"10","title":"Test project","clientSourceId":"1","complete":false,"active":true}]}"#.utf8), delay)
        }
        if path == "/api/resources/services" { return (200, Data(#"{"data":[]}"#.utf8), delay) }
        precondition(path == "/api/resources/timeEntries", "Every request must be handled by the local stub")
        if let stream = request.httpBodyStream {
            stream.open(); defer { stream.close() }
            var body = Data(), buffer = [UInt8](repeating: 0, count: 4096)
            while case let n = stream.read(&buffer, maxLength: buffer.count), n > 0 { body.append(buffer, count: n) }
            let entry = (try? JSONSerialization.jsonObject(with: body) as? [String: Any])?["time_entry"] as? [String: Any]
            pushedNote = entry?["note"] as? String
            pushedStartedAt = entry?["started_at"] as? String
        }
        let body: [String: Any] = ["ok": true, "data": ["sourceId": "999", "duration": duration as Any? ?? NSNull()]]
        return (status, try! JSONSerialization.data(withJSONObject: body), delay)
    }

    static var paths: [String] {
        lock.lock(); defer { lock.unlock() }
        return requests
    }
}

final class RegressionProtocol: URLProtocol {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let (status, data, delay) = RegressionNetwork.response(request)
        DispatchQueue.global().asyncAfter(deadline: .now() + delay) { [self] in
            if RegressionNetwork.loseResponse {
                client?.urlProtocol(self, didFailWithError: URLError(.networkConnectionLost))
                return
            }
            client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: status, httpVersion: nil, headerFields: nil)!, cacheStoragePolicy: .notAllowed)
            client?.urlProtocol(self, didLoad: data)
            client?.urlProtocolDidFinishLoading(self)
        }
    }
    override func stopLoading() {}
}

runSelfCheck()
checkSharedCases()
let authURL = AppSupport.dir.appendingPathComponent("auth.json")
let auth = ["server": "https://books.example.com", "token": "fbos_check", "businessName": "Test business",
            "catalogReady": "true"]
try JSONEncoder().encode(auth).write(to: authURL)

Task { @MainActor in
    do {
        if let scenario = ProcessInfo.processInfo.environment["MEANTIME_AUDIT_CASE"] {
            try await checkSubmissionRecovery(scenario)
            print("All regression checks passed")
            exit(0)
        }
        try await checkSubmissionRecovery("save-after-post")
        try await checkSubmissionRecovery("lost-response")
        try await checkWindowRedesign()
        try await checkUncertainPushNotice()
        try await checkFieldNeverReselects()
        try await checkPushShortcut()
        try await checkAuditFindings()
        // Exercise the real menu bar item: left click opens the attached panel; right/Control-click opens the menu.
        _ = NSApplication.shared
        let delegate = AppDelegate()
        AppDelegate.shared = delegate
        delegate.installStatusItems()
        let menuModel = AppModel.shared
        menuModel.idleMinutes = 0
        menuModel.catalog.projects = [FBProject(id: 1, title: "Website")]
        let readout = delegate.statusItem.button!
        let menu = delegate.statusMenu!
        precondition(delegate.statusItem.menu == nil, "statusItem.menu must stay nil so left clicks open the panel")
        precondition(readout.target === delegate && readout.action != nil && menu.delegate === delegate,
                     "Left click must route to the status item action; right click uses statusMenu with delegate")
        precondition(delegate.popover.behavior == .applicationDefined && delegate.popover.delegate === delegate,
                     "Panel popover must be configured with delegate")
        precondition(readout.cell?.isAccessibilityElement() == true && readout.cell?.accessibilityRole() == .button)
        // What AppKit does on open, then the Start/Pause item.
        @MainActor func toggleItem() -> NSMenuItem {
            menu.delegate!.menuNeedsUpdate!(menu)
            let item = menu.items[0]
            precondition(item.title == (menuModel.live.isRunning ? "Pause timer" : "Start timer"), "Start/Pause must be the menu's first item")
            return item
        }
        @MainActor func press(_ item: NSMenuItem) { menu.performActionForItem(at: menu.index(of: item)) }
        for banked in [0.0, 600.0] {
            menuModel.live = TimerDraft()
            menuModel.live.accumulated = banked
            menuModel.live.projectId = banked > 0 ? 1 : nil
            menuModel.now = Date()
            menuModel.syncEditFromLive()
            delegate.refreshStatus()
            precondition(readout.isEnabled && readout.accessibilityLabel()!.hasPrefix("Timer paused") && readout.image != nil)
            press(toggleItem())
            precondition(menuModel.live.isRunning)
            precondition(readout.attributedTitle.attribute(.foregroundColor, at: 0, effectiveRange: nil) as? NSColor == .systemRed)
            precondition(readout.accessibilityLabel()!.hasPrefix("Timer running"))
            precondition(AppSupport.loadState()?.live.isRunning == true)
            press(toggleItem())
            precondition(!menuModel.live.isRunning)
            precondition(readout.attributedTitle.attribute(.foregroundColor, at: 0, effectiveRange: nil) as? NSColor == .labelColor)
            precondition(readout.accessibilityLabel()!.hasPrefix("Timer paused") && menuModel.live.accumulated >= banked)
            precondition(AppSupport.loadState()?.live.isRunning == false)
            precondition(readout.title == " " + menuModel.menuTitle && !readout.appearsDisabled)
            for running in [false, true] {
                if running { menuModel.play() }
                menuModel.pushing = true
                let item = toggleItem()
                precondition(!item.isEnabled && readout.isEnabled, "Menu stays reachable mid-push; only Start/Pause is disabled")
                press(item)
                precondition(menuModel.live.isRunning == running)
                menuModel.pushing = false
                precondition(toggleItem().isEnabled)
            }
            menuModel.pause()
        }
        for (entries, text) in [(0, "0 entries"), (1, "1 entry"), (2, "2 entries")] {
            menuModel.pushLog = Array(repeating: PushRecord(at: Date(), seconds: 600, clientId: 1, projectId: 1), count: entries)
            menuModel.now = Date()
            menu.delegate!.menuNeedsUpdate!(menu)
            precondition(menu.items.contains { $0.title.hasPrefix("Today: ") && $0.title.hasSuffix(" · " + text) && !$0.isEnabled },
                         "Menu's Today line must read \(text)")
        }
        menuModel.pushLog = []
        precondition(!NSApp.windows.contains { $0.title == "Meantime" && $0.isVisible }, "Menu bar toggle must not open the window")
        var statusWrites = 0
        let titleObservation = readout.observe(\.attributedTitle) { _, _ in statusWrites += 1 }
        let imageObservation = readout.observe(\.image) { _, _ in statusWrites += 1 }
        for _ in 0..<60 { menuModel.onTick(Date()) }
        precondition(statusWrites == 0, "Unchanged paused ticks must not rewrite menu bar text or icons")
        menuModel.catalog.projects[0].title = "Website redesign A"
        menuModel.onTick(Date())
        precondition(statusWrites > 0 && readout.title == " " + menuModel.menuTitle)
        let abbreviatedTitle = readout.title
        menuModel.catalog.projects[0].title = "Website redesign B"
        menuModel.onTick(Date())
        precondition(readout.title == abbreviatedTitle && readout.toolTip!.contains("Website redesign B"),
                     "Full tooltip changes must refresh even when the abbreviated title is unchanged")
        menuModel.play()
        let start = menuModel.now
        statusWrites = 0
        menuModel.onTick(start.addingTimeInterval(1))
        precondition(statusWrites == 0, "Running seconds must not rewrite an unchanged minute readout")
        menuModel.onTick(start.addingTimeInterval(61))
        precondition(statusWrites > 0 && readout.title == " " + menuModel.menuTitle, "Minute changes must refresh the readout")
        titleObservation.invalidate(); imageObservation.invalidate()
        menuModel.pause()

        // A held combo pressed while Settings records goes to the recorder, so the duplicate check can answer.
        let savedShortcuts = menuModel.shortcuts
        let toggleCombo = KeyCombo(code: 49, modifiers: HotKey.cmd, label: "⌘Space")
        menuModel.shortcuts[.toggle] = toggleCombo
        var recorded: KeyCombo?
        delegate.shortcutRecorder = { recorded = $0 }
        delegate.runShortcut(.toggle)
        precondition(recorded == toggleCombo && !menuModel.live.isRunning, "A held combo must reach the recorder, not run")
        do {
            try delegate.changeHotKey(.panel, to: toggleCombo)
            preconditionFailure("One combo must not hold both shortcuts")
        } catch { precondition(error.localizedDescription.contains("Start or pause timer")) }
        delegate.shortcutRecorder = nil
        menuModel.shortcuts = savedShortcuts
        print("PASS: a held shortcut pressed while recording goes to the recorder; one combo can't hold both shortcuts")
        print("PASS: unchanged menu bar values cause no text/icon writes; project, tooltip, and minute changes still refresh")
        delegate.menuDidClose(menu)
        precondition(delegate.statusItem.menu == nil, "Closing the right-click menu must leave statusItem.menu nil")
        NSStatusBar.system.removeStatusItem(delegate.statusItem)
        AppDelegate.shared = nil
        print("PASS: status item routes left click to panel and right/Control-click to menu; menu Start/Pause starts/pauses empty and banked timers, persists time, and respects submission guards")

        var a = TimerDraft(); a.clientId = 1; a.projectId = 10; a.accumulated = 600
        var b = TimerDraft(); b.clientId = 1; b.projectId = 11; b.accumulated = 1200
        let model = AppModel()
        @MainActor func reset() {
            model.timers = [a, b]; model.currentId = a.id; model.pushLog = []
            model.now = Date(); model.roundMinutes = 0; model.roundDirection = .nearest
            model.idleMinutes = 0
            model.loggedIn = true
            model.dismissUndo(); model.syncEditFromLive(); model.persist()
            RegressionNetwork.configure()
        }

        reset()
        let midday = Calendar.current.startOfDay(for: Date()).addingTimeInterval(12 * 3600)
        model.now = midday
        model.pushLog = [PushRecord(at: midday, seconds: 600, clientId: 1, projectId: 10)]
        var updates = 0
        let observation = model.objectWillChange.sink { updates += 1 }
        for second in 1...60 { model.onTick(midday.addingTimeInterval(Double(second))) }
        precondition(updates == 0 && model.now == midday && model.elapsed == 600,
                     "Paused ticks must not publish unchanged UI state")
        let tomorrow = Calendar.current.date(byAdding: .day, value: 1, to: midday)!
        model.onTick(tomorrow)
        precondition(updates == 1 && model.today.entries == 0 && model.elapsed == 600,
                     "A paused timer must update today's totals across midnight without changing its clock")
        model.onTick(midday)
        precondition(updates == 2 && model.today.entries == 1, "Backward date changes must also refresh totals")
        model.play()
        let runningTick = model.now.addingTimeInterval(1)
        updates = 0
        model.onTick(runningTick)
        precondition(updates == 1 && model.now == runningTick && model.elapsed == 601,
                     "Running ticks must still advance the visible clock")
        observation.cancel()
        reset()
        model.removeTimer(model.live)
        model.onTick(Date().addingTimeInterval(11))
        precondition(model.undoMessage == nil && model.canUndo, "Paused Undo retains its exit-animation grace tick")
        model.undo()
        precondition(model.live.id == a.id && model.live.accumulated == 600)
        model.removeTimer(model.live)
        model.onTick(Date().addingTimeInterval(11))
        model.onTick(Date().addingTimeInterval(12))
        precondition(!model.canUndo, "Paused Undo must expire after its grace tick")
        model.flash("Saved")
        model.onTick(Date().addingTimeInterval(5))
        precondition(model.undoMessage == nil, "Paused status messages must still expire")
        print("PASS: paused ticks publish no changes; date rollovers, running clocks, Undo grace/expiry, and toast expiry remain intact")

        reset()
        model.removeTimer(model.live); model.play(); model.undo(); model.play()
        precondition(model.timers.filter(\.isRunning).count == 1 && model.live.id == a.id,
                     "Undo must pause the replacement before restoring the deleted timer")
        print("PASS: Undo preserves the single-running-timer invariant")

        reset(); RegressionNetwork.configure(delay: 0.2)
        let first = Task { await model.push() }
        while !model.pushing { await Task.yield() }
        model.removeTimer(a); model.switchTo(b); model.newTimer(); model.removeTimer(model.live)
        model.play(); model.editMinutes = 30; model.commitEdit()
        model.live.note = "Must not change during push"
        await model.push() // duplicate entry point while the first awaits HTTP
        precondition(model.currentId == a.id && model.timers.count == 2 && model.live.accumulated == 600)
        precondition(model.live.note == a.note)
        await first.value
        precondition(model.timers[1] == b && model.live.accumulated == 0)
        precondition(model.pushLog.count == 1 && RegressionNetwork.paths.count == 1)
        print("PASS: busy guards protect timers and prevent duplicate submissions")

        reset(); RegressionNetwork.configure(delay: 0.2)
        let captured = Task { await model.push() }
        while !model.pushing { await Task.yield() }
        model.currentId = b.id // deliberately bypass public selection guards
        await captured.value
        precondition(model.live == b && model.timers[0].accumulated == 0,
                     "Completion must update the submitted ID, never the new current row")
        print("PASS: submission completion follows the captured timer ID")

        for status in [500, 429] {
            reset(); RegressionNetwork.configure(status: status)
            await model.push()
            precondition(model.live.accumulated == 600 && model.pushError != nil)
            precondition(model.pushLog.count == 1 && model.pushLog[0].error != nil && model.pushLog[0].requested == 600,
                         "Failed pushes leave a record with the error and what was requested")
            precondition(model.today.entries == 0, "Failed records don't count toward totals")
            precondition(RegressionNetwork.paths.count == 1, "Ambiguous or throttled writes are not automatically retried")
        }
        reset(); RegressionNetwork.configure(duration: 0)
        await model.push()
        precondition(model.live.accumulated == 600 && model.pushLog.last?.error != nil && model.pushError != nil)
        reset(); RegressionNetwork.configure(duration: nil)
        await model.push()
        precondition(model.live.accumulated == 600 && model.live.pushUncertain == true)
        precondition(model.pushError == "Freshbos didn't confirm the saved time.")
        print("PASS: failures, zero results, and unverifiable results retain the clock")

        reset(); RegressionNetwork.configure(duration: 540)
        await model.push()
        precondition(model.pushLog.first?.seconds == 540 && model.lastPushed?.accumulated == 540)
        precondition(model.pushLog.first?.requested == 600 && model.pushLog.first?.entryId != nil && model.pushLog.first?.error == nil)
        precondition(model.live.accumulated == 0 && model.billingNotice?.contains("saved") == true)
        print("PASS: local totals use Freshbos' saved duration")

        reset(); RegressionNetwork.configure(unauthorized: 1)
        await model.push()
        precondition(RegressionNetwork.paths == ["/api/resources/timeEntries"] && RegressionNetwork.authorizations == ["Bearer fbos_check"])
        precondition(model.live.accumulated == 600 && model.live.pushUncertain == nil && model.pushError?.contains("Connect again") == true,
                     "A refused token saved nothing: keep the time, with no uncertainty guard")
        precondition(!model.loggedIn && Secrets.token == nil && Secrets.read(account: "server") == "https://books.example.com")
        precondition(!AppModel().loggedIn, "The forgotten token stays forgotten after relaunch")
        try Secrets.update(["token": "fbos_check"])
        print("PASS: a refused token is forgotten (address kept), sends no retry and keeps the time")

        for seconds in [1.0, 29.0] {
            reset(); model.live.accumulated = seconds; model.now = Date()
            await model.push()
            precondition(RegressionNetwork.paths.isEmpty && model.live.accumulated == seconds)
        }
        print("PASS: sub-30-second entries are blocked before HTTP")

        reset()
        model.live.accumulated = 0
        model.live.entryDate = Date().addingTimeInterval(-86400)
        model.live.customEntryDate = true
        let date = model.live.entryDate
        model.switchTo(b); model.switchTo(model.timers[0])
        precondition(model.live.entryDate == date, "Switching back must retain an explicitly chosen date")
        print("PASS: selected entry dates survive timer switching")

        let yesterday = Calendar.current.date(byAdding: .day, value: -1, to: Calendar.current.startOfDay(for: Date()))!
        let today = Calendar.current.startOfDay(for: Date())
        for (banked, custom, expected) in [(0.0, false, today), (0.99, false, today), (1.0, false, yesterday), (600.0, false, yesterday), (0.0, true, yesterday)] {
            reset()
            model.live.accumulated = banked; model.live.entryDate = yesterday; model.live.customEntryDate = custom
            model.play(); model.pause()
            precondition(model.live.entryDate == expected, "Starting an empty timer takes today's date; banked or chosen dates stay")
        }
        reset()
        model.live.accumulated = 0; model.live.entryDate = yesterday; model.live.customEntryDate = false
        model.syncEditFromLive(); model.editSeconds = 30; model.commitEdit()
        precondition(model.live.entryDate == today, "Typing time into an empty timer also takes today's date")
        for (banked, custom) in [(600.0, false), (0.0, true)] {
            reset()
            model.live.accumulated = banked; model.live.entryDate = yesterday; model.live.customEntryDate = custom
            model.syncEditFromLive(); model.editMinutes += 5; model.commitEdit()
            precondition(model.live.entryDate == yesterday, "Typing onto banked time or a chosen date leaves the date alone")
        }
        print("PASS: an empty timer's automatic date follows the day its session starts")

        reset()
        // Two days back: ten minutes before "now" can never land on it, even just after midnight.
        let twoDaysAgo = Calendar.current.date(byAdding: .day, value: -2, to: today)!
        model.live.entryDate = twoDaysAgo; model.live.customEntryDate = true
        await model.push()
        let day = DateFormatter(); day.locale = Locale(identifier: "en_US_POSIX"); day.dateFormat = "yyyy-MM-dd"
        precondition(RegressionNetwork.pushedStartedAt == day.string(from: twoDaysAgo) + "T09:00:00",
                     "Freshbos files entries by started_at's wall-clock date: send local time with no offset")
        print("PASS: started_at is local wall-clock time on the entry's day, so evening time stays on its date")

        reset()
        model.timers[0].runningSince = Date().addingTimeInterval(-10)
        model.timers[1].runningSince = Date().addingTimeInterval(-10)
        model.persist()
        let restored = AppModel()
        precondition(restored.live.isRunning && !restored.timers[1].isRunning && restored.timers[1].accumulated >= 1210)
        print("PASS: older hidden running timers are paused without losing elapsed time on load")

        reset()
        let savedAuth = AppSupport.dir.appendingPathComponent("saved-auth.json")
        try FileManager.default.moveItem(at: authURL, to: savedAuth)
        try FileManager.default.createDirectory(at: authURL, withIntermediateDirectories: false)
        do {
            _ = try await Freshbos.shared.connect(server: "books.example.com", token: "fbos_changed")
            preconditionFailure("Connection writes must report failure")
        } catch { precondition(Secrets.token == "fbos_check" && error.localizedDescription.contains("Couldn't save")) }
        try FileManager.default.moveItem(at: authURL, to: AppSupport.dir.appendingPathComponent("auth-blocker"))
        try FileManager.default.moveItem(at: savedAuth, to: authURL)
        print("PASS: a failed connection write surfaces and keeps the working token")

        reset()
        let savedState = AppSupport.dir.appendingPathComponent("saved-state.json")
        try FileManager.default.moveItem(at: AppSupport.stateURL, to: savedState)
        try FileManager.default.createDirectory(at: AppSupport.stateURL, withIntermediateDirectories: false)
        model.live.note = "Unsaved change"; model.persist()
        precondition(model.persistenceError != nil && model.live.note == "Unsaved change")
        try FileManager.default.moveItem(at: AppSupport.stateURL, to: AppSupport.dir.appendingPathComponent("state-blocker"))
        try FileManager.default.moveItem(at: savedState, to: AppSupport.stateURL)
        model.persist()
        precondition(model.persistenceError == nil && AppSupport.loadState()?.live.note == "Unsaved change")
        print("PASS: timer save failures remain visible and retry persists the retained changes")

        for (run, idle, expected) in [(600.0, 300.0, 900.0), (120, 300, 600), (28860, 28800, 660)] {
            reset()
            let idleModel = AppModel()
            let date = Date()
            idleModel.idleMinutes = 5
            idleModel.live.runningSince = date.addingTimeInterval(-run)
            precondition(!idleModel.applyIdleIfNeeded(at: date, idleSeconds: 299))
            precondition(idleModel.applyIdleIfNeeded(at: date, idleSeconds: idle))
            precondition(idleModel.idlePrompt?.elapsedBeforeIdle == expected)
            idleModel.removeIdleTime()
            precondition(idleModel.live.accumulated == expected && idleModel.live.isRunning)
            precondition(!idleModel.applyIdleIfNeeded(at: date, idleSeconds: idle), "One prompt per idle stretch")
            precondition(!idleModel.applyIdleIfNeeded(at: date, idleSeconds: 0))
            precondition(idleModel.applyIdleIfNeeded(at: date, idleSeconds: 300), "Input re-arms the warning")
            let kept = idleModel.live
            idleModel.keepIdleTime()
            precondition(idleModel.live == kept && idleModel.idlePrompt == nil)
            idleModel.pause()
        }
        print("PASS: real idle prompt/removal covers threshold, banked time, sleep, Keep and re-arming")

        reset()
        model.removeTimer(model.live)
        let deletionMessage = model.undoMessage
        model.newTimer(); model.removeTimer(model.live); model.switchTo(b)
        precondition(model.canUndo && model.undoMessage == deletionMessage)
        await model.push()
        precondition(model.canUndo && model.undoMessage == deletionMessage)
        model.undo()
        precondition(model.live.id == a.id && model.live.accumulated == 600)
        print("PASS: New, blank deletion, switching and Push preserve a pending Undo")

        for status in [200, 500] {
            reset(); RegressionNetwork.configure(status: status, delay: 1.1)
            model.live.runningSince = Date()
            model.idlePrompt = IdlePrompt(elapsedBeforeIdle: 600, idleMinutes: 5)
            let originalStart = model.live.runningSince!
            await model.push()
            precondition(model.live.isRunning)
            if status == 200 {
                precondition(model.live.accumulated == 0 && model.live.elapsed(at: Date()) >= 1)
                precondition(model.live.runningSince! >= originalStart && model.pushLog.count == 1)
                precondition(model.idlePrompt == nil && AppSupport.loadState()?.live.isRunning == true)
            } else {
                precondition(model.live.accumulated == 600 && model.live.runningSince == originalStart)
                precondition(model.pushLog.allSatisfy { $0.error != nil })
            }
        }
        print("PASS: running submissions retain request time on success and the entire clock on failure")

        reset()
        for (token, authenticated) in [("no-prefix", true), ("fbos_refused", false)] {
            RegressionNetwork.configure(); RegressionNetwork.authenticated = authenticated
            do {
                _ = try await Freshbos.shared.connect(server: "https://books.example.com", token: token)
                preconditionFailure("A bad token must not connect")
            } catch { precondition(Secrets.token == "fbos_check") }
            precondition(RegressionNetwork.paths == (authenticated ? [] : ["/api/auth/session"]), "Malformed tokens never reach the network")
        }
        RegressionNetwork.configure()
        try Secrets.update(["catalogReady": "true", "businessName": nil])
        let name = try await Freshbos.shared.connect(server: " https://Books.Example.com/settings/mcp ", token: " fbos_new\n")
        precondition(name == "Test business" && RegressionNetwork.authorizations == ["Bearer fbos_new"])
        precondition(Secrets.token == "fbos_new" && Secrets.read(account: "server") == "https://books.example.com")
        precondition(Secrets.read(account: "businessName") == "Test business" && Secrets.read(account: "catalogReady") == nil,
                     "A new connection must pull before pushing")
        try Secrets.update(["token": "fbos_check", "catalogReady": "true"])
        print("PASS: connect sends the token to the typed address only, rejects malformed or refused tokens, and requires a fresh Pull")

        reset(); model.live.serviceId = 5
        var pushedDraft = a; pushedDraft.note = "Pushed earlier"; pushedDraft.serviceId = 5
        model.lastPushed = pushedDraft
        model.pushLog = [PushRecord(at: Date(), seconds: 600, clientId: 1, projectId: 10, serviceId: 5, note: "Pushed earlier")]
        try await model.connect(server: "books.example.com", token: "fbos_check")
        precondition(model.timers.map(\.projectId) == [10, 11] && model.live.serviceId == 5 && model.pullError == nil,
                     "Reconnecting to the same Freshbos keeps the picks")
        precondition(model.lastPushed?.projectId == 10 && model.lastPushed?.serviceId == 5 && model.pushLog[0].projectId == 10)
        model.removeTimer(model.timers[1])
        RegressionNetwork.configure()
        try await model.connect(server: "https://other.example.com", token: "fbos_other")
        model.undo()
        precondition(model.timers.allSatisfy { $0.clientId == nil && $0.projectId == nil && $0.serviceId == nil },
                     "Another Freshbos reuses the same IDs for other records: picks must go, Undo's copy included")
        precondition(model.lastPushed?.projectId == nil && model.lastPushed?.clientId == nil && model.lastPushed?.serviceId == nil &&
                     model.pushLog.allSatisfy { $0.clientId == nil && $0.projectId == nil && $0.serviceId == nil })
        precondition(model.lastPushed?.note == "Pushed earlier" && model.lastPushed?.accumulated == 600 &&
                     model.pushLog.count == 1 && model.pushLog[0].seconds == 600 && model.pushLog[0].note == "Pushed earlier",
                     "Only the picks go: the last push and the push history keep their time and notes")
        precondition(model.today.seconds == 600, "Today's total still counts the earlier push")
        precondition(Set(model.timers.map(\.accumulated)) == [600, 1200] && model.timers.contains { $0.note == a.note })
        precondition(AppSupport.loadState()?.live.projectId == nil && model.catalog.projects.map(\.id) == [10])
        precondition(RegressionNetwork.authorizations.allSatisfy { $0 == "Bearer fbos_other" })
        model.resetKeepingLastPush()
        precondition(model.live.clientId == nil && model.live.projectId == nil, "New Timer from Last Push must not bring old picks back")
        try Secrets.update(["server": "https://books.example.com", "token": "fbos_check", "catalogReady": "true"])
        print("PASS: connecting to a different Freshbos clears client/project/service picks and keeps time and notes")

        reset(); model.removeTimer(model.live)
        try await Task.sleep(nanoseconds: 12_100_000_000)
        precondition(!model.canUndo && model.undoMessage == nil)
        model.undo()
        precondition(!model.timers.contains { $0.id == a.id })
        print("PASS: deletion Undo still expires after ten seconds")
        print("All regression checks passed")
        exit(0)
    } catch {
        print("Regression check failed: \(error)")
        exit(1)
    }
}
RunLoop.main.run()
