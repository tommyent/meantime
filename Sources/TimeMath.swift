import Foundation

// MARK: - Models

struct TimerDraft: Codable, Identifiable, Equatable {
    var id = UUID()
    var createdAt = Date()
    var entryDate: Date = Calendar.current.startOfDay(for: Date())
    var customEntryDate: Bool? // nil infers older saved drafts from their creation date
    var accumulated: TimeInterval = 0
    var runningSince: Date?
    var clientId: Int?
    var projectId: Int?
    var serviceId: Int?
    var note = ""
    var billable = true
    var pushUncertain: Bool? // Written before POST; cleared only on a definite outcome.

    var isRunning: Bool { runningSince != nil }

    func elapsed(at now: Date) -> TimeInterval {
        accumulated + (runningSince.map { max(0, now.timeIntervalSince($0)) } ?? 0)
    }

    /// New draft carrying over the setup (client/project/service/note/billable) of `last`.
    static func fresh(from last: TimerDraft?) -> TimerDraft {
        var d = TimerDraft()
        d.clientId = last?.clientId
        d.projectId = last?.projectId
        d.serviceId = last?.serviceId
        d.note = last?.note ?? ""
        d.billable = last?.billable ?? true
        return d
    }
}

struct FBClient: Codable, Identifiable, Hashable {
    var id: Int
    var organization: String?
    var fname: String?
    var lname: String?
    var visState: Int?

    var displayName: String {
        let org = organization?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !org.isEmpty { return org }
        return [fname, lname].compactMap { $0 }.joined(separator: " ")
    }
}

struct FBProject: Codable, Identifiable, Hashable {
    var id: Int
    var title: String
    var clientId: Int?
    var complete: Bool?
    var active: Bool?
}

struct FBService: Codable, Identifiable, Hashable {
    var id: Int
    var name: String
    var visState: Int?
}

struct Catalog: Codable {
    var clients: [FBClient] = []
    var projects: [FBProject] = []
    var services: [FBService] = []
    var pulledAt: Date?
}

/// One successful push, kept locally so the window can show today's totals.
/// One push attempt. `seconds` is what Freshbos saved (0 on failure); the rest is the debugging trail.
struct PushRecord: Codable, Equatable {
    var at: Date
    var seconds: TimeInterval
    var clientId: Int?
    var projectId: Int?
    var entryId: Int?          // Freshbos time entry id, to match against the web UI
    var requested: TimeInterval?
    var serviceId: Int?
    var note: String?
    var billable: Bool?
    var entryDate: Date?
    var error: String?         // set on a failed push; such records don't count toward totals
}

enum RoundDirection: String, Codable, CaseIterable {
    case nearest, up, down
}

/// How the full window and the menu bar panel look.
enum Theme: String, Codable, CaseIterable {
    case glass, solid
}

/// Light or dark: follow the Mac (system) or always one.
enum ColorMode: String, Codable, CaseIterable {
    case system, light, dark
}

struct PersistedState: Codable {
    var live: TimerDraft
    var recents: [TimerDraft]
    var lastPushed: TimerDraft?
    var idleMinutes: Double
    var hotKeyCode: UInt32
    var hotKeyModifiers: UInt32
    var hotKeyLabel: String?
    var roundMinutes: Int?
    var roundDirection: RoundDirection?
    var pushLog: [PushRecord]?
    var currentIndex: Int?   // position of `live` in the unified list; recents = the other rows
    var theme: Theme?
    var colorMode: ColorMode?
    var panelKeyCode: UInt32?    // the hotKey* fields above are the start/pause shortcut
    var panelKeyModifiers: UInt32?
    var panelKeyLabel: String?
}

// MARK: - Pure time math

func elapsedParts(_ t: TimeInterval) -> (hours: Int, minutes: Int, seconds: Int) {
    let s = max(0, Int(t.rounded(.towardZero)))
    return (s / 3600, (s % 3600) / 60, s % 60)
}

/// "1:24:37" — hours unpadded, like a stopwatch.
func formatHMS(_ t: TimeInterval) -> String {
    let p = elapsedParts(t)
    return String(format: "%d:%02d:%02d", p.hours, p.minutes, p.seconds)
}

/// "1:30" — for pushed/rounded durations and menubar.
func formatHM(_ t: TimeInterval) -> String {
    let p = elapsedParts(t)
    return String(format: "%d:%02d", p.hours, p.minutes)
}

func durationFromParts(hours: Int, minutes: Int, seconds: Int) -> TimeInterval? {
    guard (0..<(Int.max / 3600)).contains(hours), (0..<60).contains(minutes), (0..<60).contains(seconds) else { return nil }
    return TimeInterval(hours * 3600 + minutes * 60 + seconds)
}

/// A running clock can exceed the typing limit; displaying its value must preserve it.
func timeUnitValue(_ digits: String, current: Int, upperBound: Int) -> Int {
    // Digits too long for Int are still a number past the limit.
    let parsed = digits.isEmpty ? 0 : Int(digits) ?? upperBound
    return parsed == current ? current : min(parsed, upperBound)
}

/// Round for billing. 0 is the nearest whole minute; otherwise 15 or 30.
/// nearest: any time under half an increment still bills one, so a real stint never pushes zero.
/// up: always the next increment. down: floor — under one increment becomes 0 (refused at push).
func roundForPush(_ t: TimeInterval, incrementMinutes: Int, direction: RoundDirection) -> TimeInterval {
    let t = max(0, t).rounded(.towardZero) // the whole seconds the clock shows
    guard incrementMinutes > 0 else { return (t / 60).rounded() * 60 }
    guard t > 0 else { return 0 }
    let inc = TimeInterval(incrementMinutes * 60)
    switch direction {
    case .up: return (t / inc).rounded(.up) * inc
    case .down: return (t / inc).rounded(.down) * inc
    case .nearest:
        let r = (t / inc).rounded() * inc
        return r < inc ? inc : r
    }
}

/// Raised when the running timer crosses the idle threshold. The clock keeps
/// running; "remove" preserves banked time and returns to this run's last input.
struct IdlePrompt: Equatable {
    var elapsedBeforeIdle: TimeInterval
    var idleMinutes: Int
}

/// started_at for the Freshbos entry: (now − duration) if that lands on the entry's
/// calendar day; otherwise 09:00 local on the entry's day so it never spills to yesterday.
func startedAt(entryDate: Date, duration: TimeInterval, now: Date, calendar: Calendar = .current) -> Date {
    let candidate = now.addingTimeInterval(-duration)
    if calendar.isDate(candidate, inSameDayAs: entryDate) { return candidate }
    var comps = calendar.dateComponents([.year, .month, .day], from: calendar.startOfDay(for: entryDate))
    comps.hour = 9
    return calendar.date(from: comps) ?? entryDate
}

/// Total seconds and entry count pushed on `day`'s calendar day.
func todayTotal(_ log: [PushRecord], on day: Date, calendar: Calendar = .current) -> (seconds: TimeInterval, entries: Int) {
    let todays = log.filter { $0.error == nil && calendar.isDate($0.at, inSameDayAs: day) }
    return (todays.reduce(0) { $0 + $1.seconds }, todays.count)
}

/// Seconds pushed on `day` for one client/project pair (recents rows). Every push has a project,
/// so a timer without one has pushed nothing (records whose picks were dropped on a Freshbos switch included).
func todayTotal(_ log: [PushRecord], on day: Date, clientId: Int?, projectId: Int?, calendar: Calendar = .current) -> TimeInterval {
    guard projectId != nil else { return 0 }
    return log.filter { $0.error == nil && calendar.isDate($0.at, inSameDayAs: day) && $0.clientId == clientId && $0.projectId == projectId }
        .reduce(0) { $0 + $1.seconds }
}

/// Window subtitle: "2:00 pushed today · 1 entry".
func todaySummary(seconds: TimeInterval, entries: Int) -> String {
    entries == 0 ? "Nothing pushed today" : "\(formatHM(seconds)) pushed today · \(entries) \(entries == 1 ? "entry" : "entries")"
}

/// The notes pill: first non-blank line, and how many lines there are.
func notesPreview(_ note: String) -> (firstLine: String, lines: Int) {
    let lines = note.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
    let trimmed = lines.reversed().drop { $0.trimmingCharacters(in: .whitespaces).isEmpty }.count
    let first = lines.lazy.map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty } ?? ""
    return (first, trimmed)
}

// MARK: - Client / project suggestions

/// One pickable client/project pair. `completion` is unique: pairs sharing a label get their project ID.
struct ProjectCompletion: Equatable {
    var clientId: Int
    var projectId: Int
    var label: String
    var completion: String
}

func projectCompletions(_ catalog: Catalog) -> [ProjectCompletion] {
    let pairs: [(clientId: Int, projectId: Int, label: String)] = catalog.projects.compactMap { p in
        guard let cid = p.clientId, let c = catalog.clients.first(where: { $0.id == cid }) else { return nil }
        return (cid, p.id, "\(c.displayName) › \(p.title)")
    }
    let counts = Dictionary(pairs.map { ($0.label, 1) }, uniquingKeysWith: +)
    return pairs.map {
        ProjectCompletion(clientId: $0.clientId, projectId: $0.projectId, label: $0.label,
                          completion: counts[$0.label]! > 1 ? "\($0.label) (#\($0.projectId))" : $0.label)
    }
}

/// The pair a picked completion names, or nil unless exactly one pair matches.
func projectPair(forCompletion text: String, in catalog: Catalog) -> (clientId: Int, projectId: Int)? {
    let hits = projectCompletions(catalog).filter { $0.completion == text }
    return hits.count == 1 ? (hits[0].clientId, hits[0].projectId) : nil
}

// MARK: - Persistence

enum AppSupport {
    private(set) static var stateLoadError: String?
    static var dir: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let dir = base.appendingPathComponent("Meantime", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }

    static var stateURL: URL { dir.appendingPathComponent("state.json") }
    static var catalogURL: URL { dir.appendingPathComponent("catalog.json") }

    static func loadState() -> PersistedState? {
        stateLoadError = nil
        do {
            let data: Data
            do { data = try Data(contentsOf: stateURL) }
            catch CocoaError.fileReadNoSuchFile { return nil }
            let dec = JSONDecoder()
            dec.dateDecodingStrategy = .iso8601
            if let state = try? dec.decode(PersistedState.self, from: data) { return state }
            let corrupt = dir.appendingPathComponent("state.json.corrupt-\(UUID().uuidString)")
            try FileManager.default.moveItem(at: stateURL, to: corrupt)
            return nil
        } catch {
            stateLoadError = "Couldn't read or preserve state.json. Meantime won't overwrite it. Fix disk access, then reopen Meantime. \(error.localizedDescription)"
            return nil
        }
    }

    static func saveState(_ state: PersistedState) throws {
        if let stateLoadError { throw FBError.message(stateLoadError) }
        let enc = JSONEncoder()
        enc.outputFormatting = [.prettyPrinted, .sortedKeys]
        enc.dateEncodingStrategy = .iso8601
        try enc.encode(state).write(to: stateURL, options: .atomic)
    }

    static func loadCatalog() -> Catalog {
        guard let data = try? Data(contentsOf: catalogURL),
              let c = try? JSONDecoder().decode(Catalog.self, from: data) else { return Catalog() }
        return c
    }

    static func saveCatalog(_ catalog: Catalog) throws {
        try JSONEncoder().encode(catalog).write(to: catalogURL, options: .atomic)
    }
}
