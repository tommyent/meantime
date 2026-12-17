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
    static var tokenStatus = 200
    static var tokenError = "invalid_grant"
    static var requests: [String] = []
    static var loseResponse = false
    static var emptyClients = false
    static var catalogFailure = false
    static var pushedNote: String?
    static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [RegressionProtocol.self]
        return URLSession(configuration: configuration)
    }()

    static func configure(status: Int = 200, duration: Int? = 600, delay: Double = 0.01, unauthorized: Int = 0,
                          tokenStatus: Int = 200, tokenError: String = "invalid_grant", loseResponse: Bool = false) {
        lock.lock(); defer { lock.unlock() }
        self.status = status; self.duration = duration; self.delay = delay
        self.unauthorized = unauthorized; requests = []
        self.tokenStatus = tokenStatus; self.tokenError = tokenError
        self.loseResponse = loseResponse
        emptyClients = false; catalogFailure = false
    }

    static func response(_ request: URLRequest) -> (Int, Data, Double) {
        lock.lock(); defer { lock.unlock() }
        let path = request.url!.path
        requests.append(path)
        if path.hasSuffix("/token") {
            precondition(request.value(forHTTPHeaderField: "Content-Type") == "application/json")
            if tokenStatus != 200 {
                return (tokenStatus, try! JSONSerialization.data(withJSONObject: ["error": tokenError]), delay)
            }
            return (200, Data(#"{"access_token":"rotated-access","refresh_token":"rotated-refresh","expires_in":43200}"#.utf8), delay)
        }
        if unauthorized > 0 {
            unauthorized -= 1
            return (401, Data(#"{"message":"expired token"}"#.utf8), delay)
        }
        if path.hasSuffix("/users/me") {
            return (catalogFailure ? 500 : 200,
                    Data(#"{"response":{"id":2,"business_memberships":[{"business":{"id":2,"account_id":"second-account","name":"Test business"}}]}}"#.utf8), delay)
        }
        if path.hasSuffix("/users/clients") {
            return (200, emptyClients ? Data(#"{"response":{"result":{"clients":[],"pages":99}}}"#.utf8) :
                        Data(#"{"response":{"result":{"clients":[{"id":1,"organization":"Test client"}],"pages":1}}}"#.utf8), delay)
        }
        if path.hasSuffix("/projects") {
            return (200, Data(#"{"projects":[{"id":10,"title":"Test project","client_id":1}],"meta":{"pages":1}}"#.utf8), delay)
        }
        if path.hasSuffix("/services") { return (200, Data(#"{"services":[],"meta":{"pages":1}}"#.utf8), delay) }
        precondition(path.hasSuffix("/time_entries"), "Every non-loopback request must be handled by the local stub")
        if let stream = request.httpBodyStream {
            stream.open(); defer { stream.close() }
            var body = Data(), buffer = [UInt8](repeating: 0, count: 4096)
            while case let n = stream.read(&buffer, maxLength: buffer.count), n > 0 { body.append(buffer, count: n) }
            let entry = (try? JSONSerialization.jsonObject(with: body) as? [String: Any])?["time_entry"] as? [String: Any]
            pushedNote = entry?["note"] as? String
        }
        let body: [String: Any] = ["time_entry": ["id": 999, "duration": duration as Any? ?? NSNull()]]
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
let authURL = AppSupport.dir.appendingPathComponent("auth.json")
let auth = ["clientId": "check-client", "clientSecret": "check-secret", "access": "check-access",
            "refresh": "check-refresh", "expiry": String(Date().timeIntervalSince1970 + 86400),
            "identityId": "1", "businessId": "1", "accountId": "check", "catalogReady": "true"]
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
        // Exercise the real menu bar item: any click opens its menu; Start/Pause lives there.
        _ = NSApplication.shared
        let delegate = AppDelegate()
        AppDelegate.shared = delegate
        delegate.installStatusItems()
        let menuModel = AppModel.shared
        menuModel.idleMinutes = 0
        menuModel.catalog.projects = [FBProject(id: 1, title: "Website")]
        let readout = delegate.statusItem.button!
        let menu = delegate.statusItem.menu!
        precondition(readout.action == nil && menu.delegate === delegate, "Clicking the item must open the menu, not toggle")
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
        print("PASS: unchanged menu bar values cause no text/icon writes; project, tooltip, and minute changes still refresh")
        NSStatusBar.system.removeStatusItem(delegate.statusItem)
        AppDelegate.shared = nil
        print("PASS: menu bar click opens the menu; its Start/Pause starts/pauses empty and banked timers, persists time, and respects submission guards")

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
        precondition(model.pushError == "FreshBooks didn't confirm the saved time.")
        print("PASS: failures, zero results, and unverifiable results retain the clock")

        reset(); RegressionNetwork.configure(duration: 540)
        await model.push()
        precondition(model.pushLog.first?.seconds == 540 && model.lastPushed?.accumulated == 540)
        precondition(model.pushLog.first?.requested == 600 && model.pushLog.first?.entryId != nil && model.pushLog.first?.error == nil)
        precondition(model.live.accumulated == 0 && model.billingNotice?.contains("saved") == true)
        print("PASS: local totals use FreshBooks' saved duration")

        reset(); RegressionNetwork.configure(unauthorized: 1)
        await model.push()
        precondition(RegressionNetwork.paths.map { $0.components(separatedBy: "/").last! } == ["time_entries", "token", "time_entries"])
        precondition(model.pushLog.count == 1 && model.live.accumulated == 0)
        reset(); RegressionNetwork.configure(unauthorized: 2)
        await model.push()
        precondition(RegressionNetwork.paths.count == 3 && model.live.accumulated == 600 && model.pushError != nil)
        print("PASS: 401 refresh retries once, then preserves time on failure")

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
        model.timers[0].runningSince = Date().addingTimeInterval(-10)
        model.timers[1].runningSince = Date().addingTimeInterval(-10)
        model.persist()
        let restored = AppModel()
        precondition(restored.live.isRunning && !restored.timers[1].isRunning && restored.timers[1].accumulated >= 1210)
        print("PASS: older hidden running timers are paused without losing elapsed time on load")

        reset()
        let before = Secrets.read(account: "clientId")
        let savedAuth = AppSupport.dir.appendingPathComponent("saved-auth.json")
        try FileManager.default.moveItem(at: authURL, to: savedAuth)
        try FileManager.default.createDirectory(at: authURL, withIntermediateDirectories: false)
        do {
            try await FreshBooks.shared.applyCredentials(id: "changed-client", secret: "changed-secret")
            preconditionFailure("Credential writes must report failure")
        } catch { precondition(Secrets.read(account: "clientId") == before) }
        do {
            try Secrets.setTokens(access: "new-access", refresh: "new-refresh", expiry: Date().addingTimeInterval(43200))
            preconditionFailure("Rotated-token writes must report failure")
        } catch { precondition(Secrets.refresh == "new-refresh", "Keep rotated tokens recoverable in memory") }
        await model.push()
        precondition(RegressionNetwork.paths.isEmpty && model.live.accumulated == 600)
        try FileManager.default.moveItem(at: authURL, to: AppSupport.dir.appendingPathComponent("auth-blocker"))
        try FileManager.default.moveItem(at: savedAuth, to: authURL)
        try Secrets.savePendingTokens()
        let saved = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: authURL))
        precondition(saved["refresh"] == "new-refresh" && saved["clientId"] == before)
        print("PASS: credential failures surface; rotated tokens can be saved on retry")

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

        for (status, error) in [(400, "invalid_grant"), (500, "server_error"), (500, "invalid_grant"), (400, "invalid_request")] {
            reset()
            try Secrets.setTokens(access: "check-access", refresh: "check-refresh", expiry: Date().addingTimeInterval(86400))
            model.loggedIn = true
            RegressionNetwork.configure(unauthorized: 1, tokenStatus: status, tokenError: error)
            await model.push()
            precondition(RegressionNetwork.paths.filter { $0.hasSuffix("/token") }.count == 1)
            precondition(model.live.accumulated == 600 && model.pushLog.allSatisfy { $0.error != nil })
            let stored = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: authURL))
            if status == 400 && error == "invalid_grant" {
                precondition(!model.loggedIn && !AppModel().loggedIn && stored["access"] == nil && stored["refresh"] == nil)
                precondition(stored["clientId"] == "check-client" && stored["clientSecret"] == "check-secret")
            } else {
                precondition(model.loggedIn && stored["refresh"] == "check-refresh")
            }
        }
        print("PASS: only invalid_grant clears tokens, persists sign-out, and retains app credentials/time")

        reset(); RegressionNetwork.configure(delay: 0.2)
        async let refreshOne: Void = FreshBooks.shared.refresh()
        async let refreshTwo: Void = FreshBooks.shared.refresh()
        _ = try await (refreshOne, refreshTwo)
        precondition(RegressionNetwork.paths.filter { $0.hasSuffix("/token") }.count == 1)
        let authorization = try await FreshBooks.shared.authorizeURL(state: "check-state")
        precondition(URLComponents(url: authorization, resolvingAgainstBaseURL: false)?.queryItems?.contains(URLQueryItem(name: "state", value: "check-state")) == true)
        print("PASS: concurrent callers share one JSON refresh; authorization includes state")

        let callback = LoopbackOAuth()
        var receivedCodes: [String] = []
        callback.onCode = { receivedCodes.append($0) }
        try await callback.start(state: "callback-state", port: .any)
        let port = callback.boundPort!.rawValue
        precondition(callback.pastedCode(from: "https://127.0.0.1:8744/oauth?code=manual&state=callback-state") == "manual")
        precondition(callback.pastedCode(from: "https://127.0.0.1:8744/oauth?code=manual&state=wrong") == nil)
        let local = URLSession(configuration: .ephemeral)
        let (_, badResponse) = try await local.data(from: URL(string: "http://127.0.0.1:\(port)/oauth?code=bad&state=wrong")!)
        precondition((badResponse as? HTTPURLResponse)?.statusCode == 400 && receivedCodes.isEmpty)
        let (body, goodResponse) = try await local.data(from: URL(string: "http://127.0.0.1:\(port)/oauth?code=accepted&state=callback-state")!)
        precondition((goodResponse as? HTTPURLResponse)?.statusCode == 200 && receivedCodes == ["accepted"])
        precondition(String(decoding: body, as: UTF8.self).contains("Authorization received"))
        precondition(callback.boundPort == nil && callback.pastedCode(from: "https://127.0.0.1:8744/oauth?code=replay&state=callback-state") == nil)
        local.invalidateAndCancel()
        print("PASS: real loopback HTTP rejects bad state, accepts one callback, and sends its full response")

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
