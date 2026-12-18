import AppKit
import Combine
import Foundation
import ServiceManagement

@MainActor
final class AppModel: ObservableObject {
    static let shared = AppModel()

    // Timer state — ONE stable list; the current timer stays in it, marked by currentId.
    @Published var timers: [TimerDraft]
    @Published var currentId: UUID
    @Published var lastPushed: TimerDraft?
    @Published var pushLog: [PushRecord]
    @Published var now = Date()

    // Paused-clock edit fields; committed to `live` on every change.
    @Published var editHours = 0
    @Published var editMinutes = 0
    @Published var editSeconds = 0

    // Catalog / account
    @Published var catalog: Catalog
    @Published var loggedIn = false
    @Published var accountLabel = ""

    // Settings
    @Published var idleMinutes: Double  // 0 = idle warning off
    @Published var roundMinutes: Int    // 0 = whole minutes; else 15 / 30
    @Published var roundDirection: RoundDirection
    @Published var theme: Theme
    @Published var colorMode: ColorMode
    @Published var shortcuts: [ShortcutAction: KeyCombo]
    @Published var hotKeyError: String?
    @Published var launchAtLogin = false
    @Published var loginItemError: String?

    // Transient UI
    @Published var idlePrompt: IdlePrompt?   // idle warning; the timer keeps running
    private var idleArmed = true
    @Published var pushError: String?
    @Published var pullError: String?
    @Published var persistenceError: String?
    @Published var billingNotice: String?
    private var unsavedEntryId: Int?
    var stateRecoveryBlocked: Bool { AppSupport.stateLoadError != nil }
    @Published var pushing = false {
        didSet { AppDelegate.shared?.refreshStatus() }
    }
    @Published var pulling = false
    @Published var undoMessage: String?
    private var undoDraft: TimerDraft?
    private var undoIndex = 0
    private var undoWasCurrent = false
    private var undoExpires = Date.distantPast

    private var tick: AnyCancellable?

    init() {
        let s = AppSupport.loadState()
        persistenceError = AppSupport.stateLoadError
        var list = s?.recents ?? []
        let current = s?.live ?? TimerDraft()
        list.insert(current, at: min(max(s?.currentIndex ?? 0, 0), list.count))
        let restoredAt = Date()
        for index in list.indices where list[index].id != current.id && list[index].isRunning {
            list[index].accumulated = list[index].elapsed(at: restoredAt)
            list[index].runningSince = nil
        }
        timers = list
        currentId = current.id
        lastPushed = s?.lastPushed
        pushLog = s?.pushLog ?? []
        idleMinutes = s?.idleMinutes ?? 5
        roundMinutes = [0, 15, 30].contains(s?.roundMinutes ?? 0) ? (s?.roundMinutes ?? 0) : 0
        roundDirection = s?.roundDirection ?? .nearest
        theme = s?.theme ?? .glass
        colorMode = s?.colorMode ?? .system
        // No shortcut until one is recorded: a default can take another app's (⌃⌥⌘M took Sukusho's Maximize),
        // and 0.5.0 saved that default for everyone, so ⌃⌥⌘M in a file 0.5.0 wrote (no panel fields) is dropped too.
        var saved: [ShortcutAction: KeyCombo] = [:]
        saved[.toggle] = KeyCombo.saved(code: s?.hotKeyCode, modifiers: s?.hotKeyModifiers, label: s?.hotKeyLabel)
            .flatMap { $0.isOldDefault && s?.panelKeyCode == nil ? nil : $0 }
        saved[.panel] = KeyCombo.saved(code: s?.panelKeyCode, modifiers: s?.panelKeyModifiers, label: s?.panelKeyLabel)
        shortcuts = saved
        let authenticated = Secrets.token != nil
        loggedIn = authenticated
        catalog = authenticated && Secrets.read(account: "catalogReady") == "true" ? AppSupport.loadCatalog() : Catalog()
        accountLabel = authenticated ? (Secrets.read(account: "businessName") ?? "") : ""
        syncEditFromLive()
        tick = Timer.publish(every: 1, on: .main, in: .common).autoconnect().sink { [weak self] date in
            self?.onTick(date)
        }
    }

    // MARK: Derived

    var currentIndex: Int { timers.firstIndex { $0.id == currentId } ?? 0 }

    /// The current timer, in place in the list. Setter writes back into its row.
    var live: TimerDraft {
        get { timers[currentIndex] }
        set {
            guard !pushing else { return }
            timers[currentIndex] = newValue
        }
    }

    var elapsed: TimeInterval { live.elapsed(at: now) }

    var clientName: String { catalog.clients.first { $0.id == live.clientId }?.displayName ?? "" }
    var projectName: String { catalog.projects.first { $0.id == live.projectId }?.title ?? "" }

    var roundedElapsed: TimeInterval {
        roundForPush(elapsed, incrementMinutes: roundMinutes, direction: roundDirection)
    }

    var today: (seconds: TimeInterval, entries: Int) { todayTotal(pushLog, on: now) }

    var canUndo: Bool { undoDraft != nil }  // lifetime is the tick's job (toast + one tick of grace), not a wall-clock wall

    func label(for d: TimerDraft) -> String {
        if let p = catalog.projects.first(where: { $0.id == d.projectId })?.title { return p }
        if let line = d.note.split(whereSeparator: \.isNewline).first { return String(line.prefix(24)) }
        return "New timer"
    }

    func pairLabel(for d: TimerDraft) -> String? {
        guard let client = catalog.clients.first(where: { $0.id == d.clientId }),
              let project = catalog.projects.first(where: { $0.id == d.projectId }) else { return nil }
        return "\(client.displayName) › \(project.title)"
    }

    func selectionLabel(for d: TimerDraft) -> String {
        pairLabel(for: d) ?? (d.clientId == nil && d.projectId == nil ? "" :
            "Not in the last Pull · client \(d.clientId.map(String.init) ?? "none"), project \(d.projectId.map(String.init) ?? "none")")
    }

    /// Menubar: "1:24 · Website Red…", beside the native play/pause control.
    /// Label kept short so the item doesn't get pushed into the menubar overflow chevron.
    // Project/client live in the tooltip; the readout is just the clock.
    var menuTitle: String { formatHM(elapsed) }

    var statusToolTip: String {
        var lines: [String] = []
        let place = [clientName, projectName].filter { !$0.isEmpty }.joined(separator: " › ")
        if !place.isEmpty { lines.append(place) }
        let service = catalog.services.first { $0.id == live.serviceId }?.name ?? ""
        let detail = [service, live.note.trimmingCharacters(in: .whitespacesAndNewlines)]
            .filter { !$0.isEmpty }.joined(separator: " · ")
        if !detail.isEmpty { lines.append(detail) }
        lines.append("Today: \(formatHM(today.seconds)) pushed · \(today.entries) \(today.entries == 1 ? "entry" : "entries")")
        return lines.joined(separator: "\n")
    }

    // MARK: Persist

    @discardableResult
    func persist() -> Bool {
        // Any input change clears stale errors from the last push/pull attempt.
        if pushError != nil { pushError = nil }
        if pullError != nil { pullError = nil }
        if pushLog.count > 500 { pushLog = Array(pushLog.suffix(500)) }
        let toggle = shortcuts[.toggle], panel = shortcuts[.panel]
        do {
            try AppSupport.saveState(PersistedState(
                live: live, recents: timers.filter { $0.id != currentId }, lastPushed: lastPushed,
                idleMinutes: idleMinutes, hotKeyCode: toggle?.code ?? 0,
                hotKeyModifiers: toggle?.modifiers ?? KeyCombo.unregistrableModifiers,
                hotKeyLabel: toggle?.label ?? "", roundMinutes: roundMinutes, roundDirection: roundDirection,
                pushLog: pushLog, currentIndex: currentIndex, theme: theme, colorMode: colorMode,
                // Always written, so a file without them is 0.5.0's.
                panelKeyCode: panel?.code ?? 0, panelKeyModifiers: panel?.modifiers ?? KeyCombo.unregistrableModifiers,
                panelKeyLabel: panel?.label ?? ""
            ))
            persistenceError = nil
            unsavedEntryId = nil
            return true
        } catch {
            let saved = unsavedEntryId.map { "Freshbos already saved entry \($0). Another push and quitting are blocked until saving succeeds. " } ?? ""
            persistenceError = saved + "Timer changes aren't saved. Keep Meantime open and retry saving. \(error.localizedDescription)"
            return false
        }
    }

    func prepareToQuit() -> Bool {
        guard !pushing else {
            pushError = "Wait for the current submission before quitting."
            return false
        }
        if stateRecoveryBlocked { return true } // The original file is untouched; relaunch is the recovery path.
        return persist()
    }

    // MARK: Clock

    func onTick(_ date: Date) {
        // Paused clocks only need a date rollover; publishing each second relayouts every view.
        if live.isRunning || !Calendar.current.isDate(now, inSameDayAs: date) {
            now = date
        }
        if date > undoExpires {
            if undoMessage != nil { undoMessage = nil }   // toast leaves
            else if undoDraft != nil { undoDraft = nil }  // one tick of grace: a press during the exit animation still restores
        }
        if live.isRunning, applyIdleIfNeeded(at: date) {
            AppDelegate.shared?.presentWindow(stealFocus: false)
        }
        AppDelegate.shared?.refreshStatus()
    }

    func toggle() {
        guard !pushing, !stateRecoveryBlocked else { return }
        live.isRunning ? pause() : play()
    }

    /// An empty timer is a new session: its automatic date follows the day work starts. Banked time keeps its day.
    private func refreshDateIfEmpty() {
        guard live.elapsed(at: Date()) < 1, !timerHasCustomDate(live) else { return }
        live.entryDate = Calendar.current.startOfDay(for: Date())
    }

    func play() {
        guard !pushing, !stateRecoveryBlocked, !live.isRunning else { return }
        refreshDateIfEmpty()
        live.runningSince = Date()
        now = live.runningSince!
        idlePrompt = nil
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    func pause() {
        guard !pushing, let start = live.runningSince else { return }
        let end = Date()
        live.accumulated += max(0, end.timeIntervalSince(start))
        live.runningSince = nil
        now = end
        idlePrompt = nil // manual pause settles the idle question
        syncEditFromLive()
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    // MARK: Editing the paused clock

    func syncEditFromLive() {
        let p = elapsedParts(live.elapsed(at: now))
        editHours = p.hours
        editMinutes = p.minutes
        editSeconds = p.seconds
    }

    /// Called whenever an edit field changes; commits straight into the draft.
    func commitEdit() {
        guard !pushing, !live.isRunning,
              let t = durationFromParts(hours: editHours, minutes: editMinutes, seconds: editSeconds),
              live.accumulated != t else { return }
        refreshDateIfEmpty()
        live.accumulated = t
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    // MARK: Idle

    /// The timer never auto-pauses. Crossing the idle threshold raises a warning;
    /// the user chooses to keep the time or roll back to the last input in this run.
    func applyIdleIfNeeded(at date: Date = Date(), idleSeconds idle: TimeInterval = secondsSinceLastInput()) -> Bool {
        guard !pushing, live.isRunning, idleMinutes > 0 else { return false }
        if idle < 60 { idleArmed = true }              // user came back — re-arm for the next stretch
        guard idlePrompt == nil, idleArmed, idle >= idleMinutes * 60 else { return false }
        idleArmed = false
        idlePrompt = IdlePrompt(elapsedBeforeIdle: live.elapsed(at: date.addingTimeInterval(-idle)), idleMinutes: Int(idle / 60))
        return true
    }

    func keepIdleTime() {
        idlePrompt = nil
    }

    /// Remove this run's idle time, preserving previously banked time; keep running.
    func removeIdleTime() {
        guard !pushing, let p = idlePrompt else { return }
        live.accumulated = p.elapsedBeforeIdle
        live.runningSince = Date()
        now = live.runningSince!
        idlePrompt = nil
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    // MARK: One stable list — switching only moves the Current marker

    func switchTo(_ draft: TimerDraft, andStart: Bool = false) {
        guard !pushing, draft.id != currentId, timers.contains(where: { $0.id == draft.id }) else { return }
        if live.isRunning { pause() }
        let old = live
        currentId = draft.id
        pruneBlanks()
        refreshDateIfEmpty()
        now = Date()
        syncEditFromLive()
        if andStart {
            play()
            flash("Now timing \(label(for: live))")
        } else if old.elapsed(at: now) >= 1 {
            flash("Switched to \(label(for: live)) (paused) — \(label(for: old)) keeps \(formatHMS(old.elapsed(at: now)))")
        } else {
            flash("Switched to \(label(for: live)) (paused)")
        }
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    /// ⌘] / ⌘[ — move the Current marker through the list without reordering it.
    func switchToNext() { stepCurrent(1) }
    func switchToPrevious() { stepCurrent(-1) }

    private func stepCurrent(_ delta: Int) {
        guard timers.count > 1 else { return }
        let idx = (currentIndex + delta + timers.count) % timers.count
        switchTo(timers[idx])
    }

    func newTimer() {
        guard !pushing, !stateRecoveryBlocked else { return }
        let wasRunning = live.isRunning
        if wasRunning { pause() }
        let old = live
        let fresh = TimerDraft()
        timers.insert(fresh, at: 0)
        currentId = fresh.id
        pruneBlanks()
        now = Date()
        syncEditFromLive()
        if old.elapsed(at: now) >= 1 {
            flash("\(label(for: old)) \(wasRunning ? "paused" : "kept") with \(formatHMS(old.elapsed(at: now))) — new timer ready")
        } else if timerConfigured(old) {
            flash("\(label(for: old)) kept in the list — new timer ready")
        } else {
            flash("New timer ready")
        }
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    /// Transient feedback toast with no undo attached.
    func flash(_ message: String) {
        guard !canUndo else { return } // A status message must not replace a recoverable deletion.
        undoDraft = nil
        undoMessage = message
        undoExpires = Date().addingTimeInterval(4)
    }

    func resetKeepingLastPush() {
        guard !pushing else { return }
        if live.isRunning { pause() }
        let old = live
        let fresh = TimerDraft.fresh(from: lastPushed ?? live)
        timers.insert(fresh, at: 0)
        currentId = fresh.id
        pruneBlanks()
        now = Date()
        syncEditFromLive()
        // Nothing is lost — the previous timer keeps its row — so this is a flash, not an undo.
        flash("New timer from last push — \(label(for: old)) kept in the list")
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    /// Delete a timer. Undo for 10s when anything was configured or timed.
    func removeTimer(_ draft: TimerDraft) {
        let id = draft.id, action = "Deleted timer"
        guard !pushing, let idx = timers.firstIndex(where: { $0.id == id }) else { return }
        let isCurrent = id == currentId
        if isCurrent, live.isRunning { pause() }
        let snap = timers[idx]
        let t = snap.elapsed(at: now)
        if t >= 1 || timerConfigured(snap) {
            undoDraft = snap
            undoIndex = idx
            undoWasCurrent = isCurrent
            undoMessage = t >= 1
                ? "\(action) — \(formatHMS(t)) was on the clock"
                : "\(action) — \(label(for: snap)) setup"
            undoExpires = Date().addingTimeInterval(10)
        }
        timers.remove(at: idx)
        if timers.isEmpty { timers = [.fresh(from: lastPushed)] }
        if isCurrent {
            currentId = timers[min(idx, timers.count - 1)].id
            now = Date()
            syncEditFromLive()
        }
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    func undo() {
        guard !pushing, let stash = undoDraft else { return }
        if undoWasCurrent, live.isRunning { pause() }
        timers.insert(stash, at: min(undoIndex, timers.count))
        if undoWasCurrent {
            currentId = stash.id
            now = Date()
            syncEditFromLive()
        }
        pruneBlanks()
        dismissUndo()
        persist()
        AppDelegate.shared?.refreshStatus()
    }

    func dismissUndo() {
        undoMessage = nil
        undoDraft = nil
    }

    /// Rows must always be real: drop non-current timers with no time and no setup.
    private func pruneBlanks() {
        timers = timersPruningBlanks(timers, currentId: currentId, at: now)
    }

    // MARK: Push / Pull

    func canPush(at date: Date = Date(), confirmingUncertain: Bool = false) -> String? {
        if pushing { return "A submission is already in progress." }
        if let persistenceError { return persistenceError }
        if live.pushUncertain == true && !confirmingUncertain {
            return FBError.submissionUncertain("Confirm that no entry was saved before trying again.").localizedDescription
        }
        if !loggedIn { return "Connect to Freshbos in Settings." }
        if Secrets.read(account: "catalogReady") != "true" { return "Pull clients and projects successfully before pushing." }
        if live.elapsed(at: date) < 1 { return "Nothing to push." }
        if live.clientId == nil { return "Pick a client." }
        if live.projectId == nil { return "Pick a project." }
        let duration = roundForPush(live.elapsed(at: date), incrementMinutes: roundMinutes, direction: roundDirection)
        if duration < 1 {
            return roundMinutes == 0
                ? "Time is pushed in whole minutes. Keep at least 30 seconds before pushing."
                : "Rounds down to 0:00 — nothing to push."
        }
        return nil
    }

    func push(confirmedUncertain: Bool = false) async {
        guard !pushing else { return }
        if let why = canPush(confirmingUncertain: confirmedUncertain) { pushError = why; return }
        let submittedId = currentId
        let priorUncertainty = live.pushUncertain
        live.pushUncertain = true
        guard persist() else {
            live.pushUncertain = priorUncertainty
            pushError = persistenceError
            return
        }
        pushing = true
        pushError = nil
        billingNotice = nil
        defer { pushing = false }
        let pushedAt = Date()
        var draft = live
        let wasRunning = draft.isRunning
        draft.accumulated = roundForPush(draft.elapsed(at: pushedAt), incrementMinutes: roundMinutes, direction: roundDirection)
        draft.runningSince = nil
        let requested = draft.accumulated
        var record = PushRecord(at: pushedAt, seconds: 0, clientId: draft.clientId, projectId: draft.projectId,
                                requested: requested, serviceId: draft.serviceId, note: draft.note,
                                billable: draft.billable, entryDate: draft.entryDate)
        do {
            let result = try await Freshbos.shared.push(draft: draft, at: pushedAt)
            record.entryId = result.id
            record.seconds = result.seconds
            unsavedEntryId = result.id
            if let index = timers.firstIndex(where: { $0.id == submittedId }) {
                timers[index].pushUncertain = nil
            }
            guard result.seconds > 0 else {
                record.error = "saved zero minutes"
                pushLog.append(record)
                guard persist() else { return }
                pushError = "Freshbos saved zero minutes. Your time is still on the clock."
                return
            }
            let saved = result.seconds
            draft.accumulated = saved
            draft.pushUncertain = nil
            lastPushed = draft
            pushLog.append(record)
            // Start the next interval at the submission snapshot, retaining HTTP wait time.
            if let index = timers.firstIndex(where: { $0.id == draft.id }) {
                timers[index].accumulated = 0
                timers[index].runningSince = wasRunning ? pushedAt : nil
                timers[index].entryDate = Calendar.current.startOfDay(for: Date())
                timers[index].customEntryDate = false
            }
            now = Date()
            idlePrompt = nil
            syncEditFromLive()
            let savedLocally = persist()
            if saved != requested {
                billingNotice = "Freshbos saved \(formatHMS(saved)); requested \(formatHMS(requested))."
            }
            if savedLocally {
                flash("Pushed \(formatHM(saved)). \(wasRunning ? "Timer keeps running." : "Timer reset to zero.")")
            }
            AppDelegate.shared?.refreshStatus()
        } catch {
            let message: String
            if case .submissionUncertain(let detail) = error as? FBError {
                // Keep the durable pre-POST marker, including after a crash.
                message = detail
            } else {
                message = error.localizedDescription
                if let index = timers.firstIndex(where: { $0.id == submittedId }) {
                    timers[index].pushUncertain = nil
                }
            }
            record.error = error.localizedDescription
            pushLog.append(record)
            persist()
            loggedIn = Secrets.token != nil
            pushError = message
        }
    }

    /// Connects and pulls. Client, project and service picks are IDs in one Freshbos; another
    /// install reuses the same numbers for other records, so switching installs drops every copy
    /// of the picks (timers, last push, Undo, push history) and the old catalog. Time and notes stay.
    func connect(server: String, token: String) async throws {
        let previous = Secrets.read(account: "server")
        _ = try await Freshbos.shared.connect(server: server, token: token)
        if Secrets.read(account: "server") != previous {
            func dropPicks(_ d: inout TimerDraft) { d.clientId = nil; d.projectId = nil; d.serviceId = nil }
            for i in timers.indices { dropPicks(&timers[i]) }
            if lastPushed != nil { dropPicks(&lastPushed!) }
            if undoDraft != nil { dropPicks(&undoDraft!) }
            for i in pushLog.indices {
                pushLog[i].clientId = nil; pushLog[i].projectId = nil; pushLog[i].serviceId = nil
            }
            syncEditFromLive()
            persist()
            catalog = Catalog()
            try AppSupport.saveCatalog(catalog)
        }
        loggedIn = true
        await pull()
    }

    func pull() async {
        guard !pulling else { return }
        pulling = true
        pullError = nil
        defer { pulling = false }
        do {
            let cat = try await Freshbos.shared.pullCatalog()
            try AppSupport.saveCatalog(cat)
            try Secrets.update(["catalogReady": "true"])
            catalog = cat
            loggedIn = true
            accountLabel = Secrets.read(account: "businessName") ?? ""
        } catch {
            loggedIn = Secrets.token != nil
            pullError = error.localizedDescription
        }
    }

    func pullIfStale() {
        guard loggedIn, !pulling,
              (catalog.pulledAt ?? .distantPast) < Date().addingTimeInterval(-86_400) else { return }
        Task { await pull() }
    }

    func logOut() throws {
        try Secrets.signOut()
        loggedIn = false
        accountLabel = ""
        catalog = Catalog()
        try AppSupport.saveCatalog(catalog)
    }

    func refreshLoginItem() {
        launchAtLogin = SMAppService.mainApp.status == .enabled
    }

    func setLaunchAtLogin(_ enabled: Bool) {
        loginItemError = nil
        do {
            if enabled { try SMAppService.mainApp.register() }
            else { try SMAppService.mainApp.unregister() }
            if enabled && SMAppService.mainApp.status == .requiresApproval {
                loginItemError = "Launch at login is awaiting approval from macOS."
            }
        } catch {
            loginItemError = "Couldn't change launch at login. \(error.localizedDescription)"
        }
        refreshLoginItem()
    }
}

// MARK: - Pure switch-list logic (covered by `Meantime --check`)

/// One retention rule everywhere: banked time, or anything the user configured.
/// (Toasts, list retention, and Undo must never disagree about what was kept.)
func timerWorthKeeping(_ d: TimerDraft, at now: Date) -> Bool {
    d.elapsed(at: now) >= 1 || timerConfigured(d)
}

func timerHasCustomDate(_ d: TimerDraft) -> Bool {
    d.customEntryDate ?? !Calendar.current.isDate(d.entryDate, inSameDayAs: d.createdAt)
}

/// Any configured field deserves retention and Undo, even before a project is picked.
func timerConfigured(_ d: TimerDraft) -> Bool {
    d.clientId != nil || d.projectId != nil || d.serviceId != nil
        || !d.note.isEmpty || !d.billable || timerHasCustomDate(d)
}

/// Blank rows (no time, no setup) are noise — but the current timer always keeps its row.
func timersPruningBlanks(_ timers: [TimerDraft], currentId: UUID, at now: Date) -> [TimerDraft] {
    timers.filter { $0.id == currentId || timerWorthKeeping($0, at: now) }
}

func secondsSinceLastInput() -> CFTimeInterval {
    CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: CGEventType(rawValue: ~0)!)
}
