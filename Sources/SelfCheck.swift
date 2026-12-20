import AppKit
import Foundation

/// `Meantime --check` — checks that run in debug and release for every non-trivial pure function.
func runSelfCheck() {
    let now = Date(timeIntervalSince1970: 1_700_000_000)

    // Elapsed
    var d = TimerDraft()
    d.runningSince = now.addingTimeInterval(-120)
    precondition(abs(d.elapsed(at: now) - 120) < 0.01, "elapsed while running")
    d.accumulated = 60
    d.runningSince = now.addingTimeInterval(-30)
    precondition(abs(d.elapsed(at: now) - 90) < 0.01, "elapsed accumulated+running")
    d.accumulated = 60
    d.runningSince = now
    precondition(d.elapsed(at: now.addingTimeInterval(-30)) == 60, "clock rollback cannot subtract time")

    // Evaluating at the last input preserves earlier banked time, even before this run.
    d.accumulated = 600
    d.runningSince = now.addingTimeInterval(-600)
    precondition(d.elapsed(at: now.addingTimeInterval(-300)) == 900)
    precondition(d.elapsed(at: now.addingTimeInterval(-900)) == 600)

    // Formatting / parts
    precondition(formatHMS(90) == "0:01:30")
    precondition(formatHMS(5025) == "1:23:45")
    precondition(formatHM(5400) == "1:30")
    precondition(elapsedParts(601) == (0, 10, 1))
    precondition(durationFromParts(hours: 0, minutes: 10, seconds: 0) == 600, "10 in m is ten minutes")
    precondition(durationFromParts(hours: 10, minutes: 0, seconds: 0) == 36_000)
    precondition(durationFromParts(hours: 0, minutes: 60, seconds: 0) == nil)
    precondition(durationFromParts(hours: 1000, minutes: 0, seconds: 1) == 3_600_001,
                 "A long running timer must survive paused-clock synchronization")
    precondition(durationFromParts(hours: -1, minutes: 0, seconds: 0) == nil)
    precondition(durationFromParts(hours: Int.max, minutes: 0, seconds: 0) == nil)
    precondition(timeUnitValue("1000", current: 1000, upperBound: 999) == 1000,
                 "Programmatic clock values must not be clamped by the editor")
    precondition(timeUnitValue("1000", current: 0, upperBound: 999) == 999,
                 "Typing still respects the existing limit")
    precondition(timeUnitValue("", current: 59, upperBound: 59) == 0)
    precondition(timeUnitValue("99999999999999999999", current: 5, upperBound: 59) == 59,
                 "a paste too long for Int clamps to the limit, never to zero")

    // Rounding — nearest
    precondition(roundForPush(0, incrementMinutes: 15, direction: .nearest) == 0)
    precondition(roundForPush(60, incrementMinutes: 0, direction: .nearest) == 60)
    precondition(roundForPush(60, incrementMinutes: 15, direction: .nearest) == 900, "1 min never bills as zero")
    precondition(roundForPush(22 * 60, incrementMinutes: 15, direction: .nearest) == 900)
    precondition(roundForPush(23 * 60, incrementMinutes: 15, direction: .nearest) == 1800)
    precondition(roundForPush(8 * 60, incrementMinutes: 30, direction: .nearest) == 1800)
    // Rounding — up
    precondition(roundForPush(60, incrementMinutes: 15, direction: .up) == 900)
    precondition(roundForPush(15 * 60, incrementMinutes: 15, direction: .up) == 900, "exact increment stays put")
    precondition(roundForPush(16 * 60, incrementMinutes: 15, direction: .up) == 1800)
    // Rounding — down
    precondition(roundForPush(14 * 60, incrementMinutes: 15, direction: .down) == 0, "under one increment floors to zero")
    precondition(roundForPush(16 * 60, incrementMinutes: 15, direction: .down) == 900)
    precondition(roundForPush(44 * 60, incrementMinutes: 30, direction: .down) == 1800)
    // Rounding works on the whole seconds the clock shows: 0:15:00 with up to 15 pushes 0:15.
    precondition(roundForPush(900.12, incrementMinutes: 15, direction: .up) == 900, "sub-seconds never add an increment")
    precondition(roundForPush(1800.5, incrementMinutes: 30, direction: .up) == 1800)
    precondition(roundForPush(900.9, incrementMinutes: 15, direction: .nearest) == 900)
    precondition(roundForPush(960.4, incrementMinutes: 15, direction: .down) == 900)
    precondition(roundForPush(0.5, incrementMinutes: 15, direction: .nearest) == 0, "a clock at 0:00:00 pushes nothing")
    // Whole-minute normalization, including the zero-result boundary.
    for (input, saved) in [(0, 0), (1, 0), (29, 0), (30, 60), (59, 60), (60, 60), (61, 60), (89, 60), (90, 120)] {
        precondition(roundForPush(Double(input), incrementMinutes: 0, direction: .nearest) == Double(saved))
    }
    for increment in [15, 30] {
        let seconds = Double(increment * 60)
        precondition(roundForPush(seconds - 1, incrementMinutes: increment, direction: .down) == 0)
        precondition(roundForPush(seconds, incrementMinutes: increment, direction: .up) == seconds)
        precondition(roundForPush(seconds + 1, incrementMinutes: increment, direction: .up) == seconds * 2)
        precondition(roundForPush(seconds * 1.5 - 1, incrementMinutes: increment, direction: .nearest) == seconds)
        precondition(roundForPush(seconds * 1.5, incrementMinutes: increment, direction: .nearest) == seconds * 2)
    }

    // started_at day clipping
    let cal = Calendar(identifier: .gregorian)
    var comps = DateComponents(); comps.year = 2026; comps.month = 8; comps.day = 29; comps.hour = 15
    let afternoon = cal.date(from: comps)!
    precondition(cal.isDate(startedAt(entryDate: afternoon, duration: 3600, now: afternoon, calendar: cal), inSameDayAs: afternoon))
    comps.hour = 0; comps.minute = 10
    let early = cal.date(from: comps)!
    let clipped = startedAt(entryDate: early, duration: 7200, now: early, calendar: cal)
    precondition(cal.component(.hour, from: clipped) == 9, "would spill yesterday → 09:00")

    // Today totals
    let noon = Calendar.current.date(bySettingHour: 12, minute: 0, second: 0, of: now)! // an hour earlier is the same local day in every zone
    let log = [
        PushRecord(at: noon, seconds: 900, clientId: 1, projectId: 10),
        PushRecord(at: noon.addingTimeInterval(-3600), seconds: 1800, clientId: 1, projectId: 10),
        PushRecord(at: noon.addingTimeInterval(-90_000), seconds: 3600, clientId: 1, projectId: 10),
        PushRecord(at: noon, seconds: 600, clientId: 2, projectId: 20),
        PushRecord(at: noon, seconds: 0, clientId: 1, projectId: 10, requested: 900, error: "network"), // failed: excluded
    ]
    let total = todayTotal(log, on: noon)
    precondition(total.seconds == 3300 && total.entries == 3, "today total skips other days")
    precondition(todayTotal(log, on: noon, clientId: 1, projectId: 10) == 2700, "per-project today total")
    precondition(todayTotal(log, on: noon, clientId: 3, projectId: 30) == 0)
    precondition(todayTotal([PushRecord(at: noon, seconds: 600)], on: noon, clientId: nil, projectId: nil) == 0,
                 "an unassigned timer shows nothing pushed, even beside records with no project")

    // Error tidying
    precondition(FBError.tidy(#"{"message":"boom"}"#) == "boom")
    precondition(FBError.tidy(#"{"ok":false,"error":"This API token is read-only"}"#) == "This API token is read-only")
    precondition(FBError.tidy("plain text") == "plain text")

    // Unified list: pruning drops blank rows but never the current one
    var a = TimerDraft(); a.accumulated = 100
    let blank = TimerDraft()
    var c = TimerDraft(); c.clientId = 1; c.projectId = 10 // configured, zero clock
    let pruned = timersPruningBlanks([a, blank, c], currentId: a.id, at: now)
    precondition(pruned.map(\.id) == [a.id, c.id], "blank non-current row is pruned; order stable")
    let keepCurrent = timersPruningBlanks([a, blank, c], currentId: blank.id, at: now)
    precondition(keepCurrent.map(\.id) == [a.id, blank.id, c.id], "current row survives even when blank")

    // Keep/undo eligibility — retention and toast must use the same rule
    precondition(timerWorthKeeping(a, at: now), "banked time deserves a row")
    precondition(timerWorthKeeping(c, at: now), "client+project setup deserves a row")
    precondition(!timerWorthKeeping(TimerDraft(), at: now), "blank draft does not")
    precondition(timerConfigured(c), "setup deserves undo")
    var noted = TimerDraft(); noted.note = "call notes"
    precondition(timerConfigured(noted), "notes alone deserve undo")
    precondition(timerWorthKeeping(noted, at: now), "notes-only draft survives switch/new-timer")
    var clientOnly = TimerDraft(); clientOnly.clientId = 7
    precondition(timerWorthKeeping(clientOnly, at: now), "client-only draft survives")
    var projectOnly = TimerDraft(); projectOnly.projectId = 9
    precondition(timerWorthKeeping(projectOnly, at: now), "project-only draft survives")
    precondition(!timerConfigured(TimerDraft()), "blank draft has nothing to undo")
    var serviceOnly = TimerDraft(); serviceOnly.serviceId = 1
    var nonbillable = TimerDraft(); nonbillable.billable = false
    var backdated = TimerDraft(); backdated.entryDate = backdated.createdAt.addingTimeInterval(-86400)
    for draft in [serviceOnly, nonbillable, backdated] {
        precondition(timerConfigured(draft) && timerWorthKeeping(draft, at: now), "all setup fields deserve retention and Undo")
    }
    backdated.customEntryDate = false
    precondition(!timerHasCustomDate(backdated), "a submitted timer's automatic date remains reusable")
    // If a toast would claim "kept" (timerConfigured), retention must agree.
    for d in [c, noted, clientOnly, projectOnly] where timerConfigured(d) {
        precondition(timerWorthKeeping(d, at: now), "toast and retention agree")
    }

    // Window subtitle, every boundary count
    precondition(todaySummary(seconds: 0, entries: 0) == "Nothing pushed today")
    precondition(todaySummary(seconds: 7200, entries: 1) == "2:00 pushed today · 1 entry")
    precondition(todaySummary(seconds: 5400, entries: 2) == "1:30 pushed today · 2 entries")

    // Notes pill preview: first non-blank line, trailing blank lines not counted
    for (note, first, lines) in [("", "", 0), ("  \n\t", "", 0), ("Email blast", "Email blast", 1),
                                 ("\n  Second line  \nthird\n\n", "Second line", 3), ("a\r\nb", "a", 2)] {
        let p = notesPreview(note)
        precondition(p.firstLine == first && p.lines == lines, "notes preview of \(note.debugDescription)")
    }

    // Project suggestions: completions are unique, and only an exact completion selects a pair
    let catalog = Catalog(clients: [FBClient(id: 1, organization: "Acme"), FBClient(id: 2, organization: "Globex")],
                          projects: [FBProject(id: 10, title: "Site", clientId: 1), FBProject(id: 11, title: "Site", clientId: 1),
                                     FBProject(id: 12, title: "Blog", clientId: 1), FBProject(id: 20, title: "Site", clientId: 2),
                                     FBProject(id: 30, title: "Orphan", clientId: 9), FBProject(id: 31, title: "No client")])
    let completions = projectCompletions(catalog)
    precondition(completions.map(\.completion) == ["Acme › Site (#10)", "Acme › Site (#11)", "Acme › Blog", "Globex › Site"],
                 "same-titled projects under one client get distinct completions; unknown clients are skipped")
    precondition(Set(completions.map(\.completion)).count == completions.count)
    for (text, pair) in [("Acme › Site (#10)", [1, 10]), ("Acme › Site (#11)", [1, 11]), ("Acme › Blog", [1, 12]),
                         ("Globex › Site", [2, 20]), ("Acme › Site", nil), ("Acme", nil), ("", nil)] as [(String, [Int]?)] {
        precondition(projectPair(forCompletion: text, in: catalog).map { [$0.clientId, $0.projectId] } == pair,
                     "completion \(text.debugDescription)")
    }

    // Hotkey labels
    precondition(HotKey.label(modifiers: HotKey.cmd | HotKey.option | HotKey.control, key: "t") == "⌃⌥⌘T")
    precondition(HotKey.label(modifiers: HotKey.cmd | HotKey.shift, key: "p") == "⇧⌘P")
    // ⇧⌘7 (kVK_ANSI_7) is named by its keycap, not the shifted "&".
    if let shifted = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.shift, .command], timestamp: 0,
                                      windowNumber: 0, context: nil, characters: "&", charactersIgnoringModifiers: "&",
                                      isARepeat: false, keyCode: 26) {
        precondition(HotKey.label(modifiers: HotKey.cmd | HotKey.shift, key: HotKey.keyName(shifted)) == "⇧⌘7",
                     "shifted digit label: \(HotKey.keyName(shifted))")
    }
    // Recorded through keyName, as Settings does: the layout's control codes must not reach the label.
    for (code, chars, name) in [(122, "\u{f704}", "F1"), (126, "\u{f700}", "↑"), (51, "\u{7f}", "⌫"),
                                (117, "\u{f728}", "⌦"), (115, "\u{f729}", "↖"), (116, "\u{f72c}", "⇞")] as [(UInt16, String, String)] {
        let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command, timestamp: 0,
                                     windowNumber: 0, context: nil, characters: chars, charactersIgnoringModifiers: chars,
                                     isARepeat: false, keyCode: code)!
        precondition(HotKey.label(modifiers: HotKey.cmd, key: HotKey.keyName(event)) == "⌘" + name,
                     "key \(code) label: \(HotKey.label(modifiers: HotKey.cmd, key: HotKey.keyName(event)).unicodeScalars.map { String($0.value, radix: 16) })")
    }
    for (key, name) in [("\u{f700}", "↑"), ("\u{f701}", "↓"), ("\u{f702}", "←"), ("\u{f703}", "→"),
                        ("\u{f704}", "F1"), ("\u{f70f}", "F12"), ("\u{f726}", "F35"), ("\t", "⇥"), (" ", "Space")] {
        precondition(HotKey.label(modifiers: HotKey.control, key: key) == "⌃" + name)
    }
    // A saved shortcut needs ⌘, ⌃ or ⌥; "none" is saved as Caps Lock alone, and 0.5.0's saved default is spotted.
    precondition(KeyCombo.saved(code: 45, modifiers: HotKey.cmd | HotKey.option, label: "⌥⌘N")
                 == KeyCombo(code: 45, modifiers: 2304, label: "⌥⌘N"))
    precondition(KeyCombo.saved(code: 0, modifiers: KeyCombo.unregistrableModifiers, label: "") == nil)
    precondition(KeyCombo.saved(code: 0, modifiers: 0, label: nil) == nil)
    precondition(KeyCombo.saved(code: nil, modifiers: nil, label: nil) == nil)
    precondition(KeyCombo.saved(code: 0x2E, modifiers: HotKey.control | HotKey.option | HotKey.cmd, label: nil)?.isOldDefault == true)
    precondition(KeyCombo.saved(code: 0x2E, modifiers: HotKey.option | HotKey.cmd, label: "⌥⌘M")?.isOldDefault == false)

    // The panel shortcut opens the window when the menu bar item is hidden. Positions measured on a notched Mac
    // with a full menu bar: the overflowed item sat left of the notch, under the app menus.
    let notch = (left: Optional(NSRect(x: 0, y: 1073.5, width: 762.5, height: 33.5)),
                 right: Optional(NSRect(x: 947.5, y: 1073.5, width: 762.5, height: 33.5)))
    precondition(!AppDelegate.menuBarItemShows(center: NSPoint(x: 591.75, y: 1090), beside: notch, rightToLeft: false))
    precondition(!AppDelegate.menuBarItemShows(center: NSPoint(x: 855, y: 1090), beside: notch, rightToLeft: false))
    precondition(AppDelegate.menuBarItemShows(center: NSPoint(x: 1307, y: 1090), beside: notch, rightToLeft: false))
    precondition(AppDelegate.menuBarItemShows(center: NSPoint(x: 591.75, y: 1090), beside: notch, rightToLeft: true))
    precondition(AppDelegate.menuBarItemShows(center: NSPoint(x: 591.75, y: 1090), beside: (nil, nil), rightToLeft: false))

    // The token only ever goes to an https origin, or plain http on this Mac.
    for (typed, origin) in [("books.example.com", "https://books.example.com"),
                            (" \"https://Books.Example.com/invoices?x=1#y\" ", "https://books.example.com"),
                            ("https://user:pw@books.example.com:8443/a", "https://books.example.com:8443"),
                            ("http://localhost:5173/settings", "http://localhost:5173")] {
        precondition(Freshbos.serverURL(typed)?.absoluteString == origin, typed)
    }
    for typed in ["", "http://books.example.com", "http://127.0.0.1:5173", "ftp://books.example.com", "https://"] {
        precondition(Freshbos.serverURL(typed) == nil, typed)
    }

    // Status item click routing: left click opens the attached panel; right click and Control-click open the menu.
    precondition(statusItemClickAction(eventType: .leftMouseUp, modifierFlags: []) == .togglePanel, "left click toggles panel")
    precondition(statusItemClickAction(eventType: .leftMouseDown, modifierFlags: []) == .togglePanel, "left down toggles panel")
    precondition(statusItemClickAction(eventType: .leftMouseUp, modifierFlags: [.command]) == .togglePanel, "command-left toggles panel")
    precondition(statusItemClickAction(eventType: .leftMouseUp, modifierFlags: [.shift, .option]) == .togglePanel, "shift/option-left toggles panel")
    precondition(statusItemClickAction(eventType: nil, modifierFlags: []) == .togglePanel, "nil event defaults to panel")
    precondition(statusItemClickAction(eventType: .rightMouseUp, modifierFlags: []) == .showMenu, "right click opens menu")
    precondition(statusItemClickAction(eventType: .rightMouseDown, modifierFlags: []) == .showMenu, "right down opens menu")
    precondition(statusItemClickAction(eventType: .leftMouseUp, modifierFlags: [.control]) == .showMenu, "control-left click opens menu")
    precondition(statusItemClickAction(eventType: .leftMouseDown, modifierFlags: [.control]) == .showMenu, "control-left down opens menu")

    print("self-check OK")
}
