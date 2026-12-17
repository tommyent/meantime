import AppKit
import SwiftUI

struct MainView: View {
    @EnvironmentObject var model: AppModel
    @State private var showSettings = false
    @State private var query = ""
    @State private var confirmTinyPush = false
    @State private var confirmUncertainPush = false
    @State private var confirmDelete: TimerDraft?
    @State private var editingNotes = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 14) {
                if let prompt = model.idlePrompt {
                    idlePromptBanner(prompt)
                }
                if let error = model.hotKeyError {
                    notice(error, systemImage: "keyboard", color: .red)
                }
                if let error = model.persistenceError {
                    VStack(alignment: .leading, spacing: 6) {
                        notice(error, systemImage: "exclamationmark.circle.fill", color: .red)
                        Button("Retry saving") { model.persist() }
                            .controlSize(.small)
                    }
                }
                if !model.stateRecoveryBlocked {
                    liveEditor
                }
            }
            .padding(20)

            if model.stateRecoveryBlocked {
                Spacer(minLength: 0)
            } else {
                Divider().padding(.horizontal, 20)
                timersHeader
                    .padding(.horizontal, 20)
                    .padding(.top, 12)
                    .padding(.bottom, 2)
                timerList
            }

            if let message = model.undoMessage {
                undoFooter(message)
            }
        }
        .frame(minWidth: 440, minHeight: 500)
        .navigationTitle("Meantime")
        .navigationSubtitle(todaySummary(seconds: model.today.seconds, entries: model.today.entries))
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                if model.pulling {
                    ProgressView()
                        .controlSize(.small)
                        .accessibilityLabel("Pulling from FreshBooks")
                } else {
                    Button("Pull from FreshBooks", systemImage: "arrow.down") { Task { await model.pull() } }
                        .disabled(!model.loggedIn)
                        .help(model.loggedIn ? "Pull clients and projects from FreshBooks" : "Sign in first (Settings)")
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button("Settings", systemImage: "gearshape") { showSettings = true }
                    .help("Settings")
            }
        }
        .sheet(isPresented: $showSettings) { SettingsView() }
        .confirmationDialog(
            "Delete \(confirmDelete.map(model.label) ?? "timer")? \(formatHMS(confirmDelete?.elapsed(at: model.now) ?? 0)) \(confirmDelete?.pushUncertain == true ? "may already have been saved to FreshBooks. This only deletes the local timer." : "hasn't been pushed to FreshBooks.")",
            isPresented: Binding(get: { confirmDelete != nil }, set: { if !$0 { confirmDelete = nil } }),
            titleVisibility: .visible
        ) {
            Button("Delete timer", role: .destructive) { confirmDelete.map(model.removeTimer) }
        }
        .onAppear {
            syncQueryFromLive()
            model.pullIfStale()
        }
        .onChange(of: model.live.clientId) { _, _ in syncQueryFromLive() }
        .onChange(of: model.live.projectId) { _, _ in syncQueryFromLive() }
        .onChange(of: model.currentId) { _, _ in syncQueryFromLive() }
        .onChange(of: model.catalog.pulledAt) { _, _ in syncQueryFromLive() }
        .onChange(of: model.editHours) { _, _ in model.commitEdit() }
        .onChange(of: model.editMinutes) { _, _ in model.commitEdit() }
        .onChange(of: model.editSeconds) { _, _ in model.commitEdit() }
    }

    // MARK: Pieces

    private func notice(_ text: String, systemImage: String, color: Color) -> some View {
        Label {
            Text(text)
                .foregroundStyle(color)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true) // wrap; never truncate a warning
        } icon: {
            Image(systemName: systemImage).foregroundStyle(color)
        }
        .font(.callout)
    }

    private func idlePromptBanner(_ prompt: IdlePrompt) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Label {
                Text("Idle for \(prompt.idleMinutes) min — the timer is still running.")
            } icon: {
                Image(systemName: "clock.badge.exclamationmark").foregroundStyle(.orange)
            }
            HStack(spacing: 10) {
                Button("Keep time") { model.keepIdleTime() }
                Button("Remove idle time (back to \(formatHMS(prompt.elapsedBeforeIdle)))") { model.removeIdleTime() }
            }
            .controlSize(.small)
        }
        .font(.callout)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Idle warning. Idle for \(prompt.idleMinutes) \(prompt.idleMinutes == 1 ? "minute" : "minutes"); the timer is still running. Choose Keep time, or Remove idle time to roll back to \(formatHMS(prompt.elapsedBeforeIdle)).")
    }

    private var liveEditor: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(alignment: .center, spacing: 14) {
                playPauseButton
                VStack(alignment: .leading, spacing: 0) {
                    ClockFace()
                    clockCaption
                }
                Spacer(minLength: 8)
                VStack(spacing: 3) {
                    pushButton
                    Text("⌘↩")
                        .font(.caption2)
                        .foregroundStyle(.tertiary)
                }
            }

            if let err = model.pushError ?? model.pullError {
                notice(err, systemImage: "exclamationmark.circle.fill", color: .red)
            }
            if model.live.pushUncertain == true && !model.pushing {
                notice("This timer may already have been saved. Check FreshBooks before pushing again.",
                       systemImage: "exclamationmark.triangle.fill", color: .orange)
            }
            if let notice = model.billingNotice {
                Label {
                    Text(notice)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                } icon: {
                    Image(systemName: "info.circle").foregroundStyle(.secondary)
                }
                .font(.callout)
            }

            GlassEffectContainer(spacing: 10) {
                VStack(alignment: .leading, spacing: 10) {
                    ClientProjectPicker(query: $query)
                    NotesField(editing: $editingNotes, onPush: pushTapped)
                }
            }

            entryDetails
        }
        .disabled(model.pushing)
    }

    private var playPauseButton: some View {
        Button {
            model.toggle()
        } label: {
            Image(systemName: model.live.isRunning ? "pause.fill" : "play.fill")
                .font(.title2)
                .frame(width: 36, height: 36)
        }
        .buttonStyle(.glass)
        .buttonBorderShape(.circle)
        .help(model.live.isRunning ? "Pause" : "Start")
        .accessibilityLabel(model.live.isRunning ? "Pause timer" : "Start timer")
    }

    private var clockCaption: some View {
        HStack(spacing: 6) {
            if model.live.isRunning {
                Image(systemName: "circle.fill").imageScale(.small).foregroundStyle(.green)
                Text("Running").foregroundStyle(.green)
            } else {
                Text("Paused")
            }
            if let preview = pushPreview {
                Text("·")
                Text(preview.text).foregroundStyle(preview.warning ? Color.orange : Color.secondary)
            }
        }
        .font(.subheadline)
        .foregroundStyle(.secondary)
        .lineLimit(1)
        .fixedSize()
        .accessibilityElement(children: .combine)
    }

    private var pushPreview: (text: String, warning: Bool)? {
        guard model.elapsed >= 1 else { return nil }
        if model.roundMinutes == 0 {
            return model.roundedElapsed == 0
                ? ("Under 30s won't save in FreshBooks", true)
                : ("Pushes as \(formatHM(model.roundedElapsed)) · nearest minute", false)
        }
        let dir = switch model.roundDirection {
        case .nearest: "nearest"
        case .up: "up to"
        case .down: "down to"
        }
        return ("Pushes as \(formatHM(model.roundedElapsed)) · \(dir) \(model.roundMinutes) min", false)
    }

    private var pushButton: some View {
        Button(model.pushing ? "Pushing…" : "Push", systemImage: "arrow.up") { pushTapped() }
            .buttonStyle(.borderedProminent)
            .buttonBorderShape(.capsule)
            .controlSize(.extraLarge)
            .fixedSize()
            .keyboardShortcut(.return, modifiers: .command)
            .disabled(model.pushing)
            .help(model.live.isRunning ? "Submit time so far and keep timing" : "Submit time and reset the clock")
            .accessibilityLabel("Push hours")
            .confirmationDialog(
                "Only \(formatHMS(model.elapsed)) on the clock — rounding bills \(formatHM(model.roundedElapsed)).",
                isPresented: $confirmTinyPush
            ) {
                Button("Push \(formatHM(model.roundedElapsed))") { Task { await model.push() } }
            }
            .confirmationDialog(
                "FreshBooks may already have saved this timer. Check FreshBooks for the previous entry. Push \(formatHM(model.roundedElapsed)) again only if you verified no entry was saved.",
                isPresented: $confirmUncertainPush, titleVisibility: .visible
            ) {
                Button("I checked — push again") { Task { await model.push(confirmedUncertain: true) } }
            }
    }

    /// Service, billable and date on one line; they used to sit behind a "More" disclosure.
    private var entryDetails: some View {
        HStack(spacing: 14) {
            Picker("Service", selection: Binding(
                get: { model.live.serviceId ?? -1 },
                set: { model.live.serviceId = $0 == -1 ? nil : $0; model.persist() }
            )) {
                Text("No service").tag(-1)
                ForEach(model.catalog.services) { s in
                    Text(s.name).tag(s.id)
                }
            }
            .labelsHidden()
            .controlSize(.large)
            .fixedSize()
            Spacer(minLength: 0)
            Toggle("Billable", isOn: Binding(
                get: { model.live.billable },
                set: { model.live.billable = $0; model.persist() }
            ))
            .toggleStyle(.switch)
            .controlSize(.small)
            DatePicker("Entry date", selection: Binding(
                get: { model.live.entryDate },
                set: { model.live.entryDate = $0; model.live.customEntryDate = true; model.persist() }
            ), in: ...Date(), displayedComponents: .date)
            .labelsHidden()
            .datePickerStyle(.compact)
            .fixedSize()
        }
        .font(.callout)
    }

    private var timersHeader: some View {
        HStack(spacing: 8) {
            Text("Timers").font(.headline)
            Spacer()
            Button("New Timer", systemImage: "plus") {
                model.newTimer()
                query = ""
            }
            .labelStyle(.iconOnly)
            .buttonStyle(.bordered)
            .buttonBorderShape(.circle)
            .help("Pauses the current timer, keeps it in the list, and starts a blank one. (⌘N)")
            Menu("More Timer Actions", systemImage: "ellipsis") {
                Button("New Timer from Last Push") { model.resetKeepingLastPush() }
                    .disabled(model.lastPushed == nil)
                Divider()
                Button("Delete Current Timer", role: .destructive) { requestDelete(model.live) }
            }
            .labelStyle(.iconOnly)
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.bordered)
            .buttonBorderShape(.circle)
            .fixedSize()
            .help("New timer from the last push, or delete the current timer")
        }
        .disabled(model.pushing)
    }

    private var timerList: some View {
        List(selection: model.timerSelection) {
            ForEach(model.timers) { r in
                TimerRow(timer: r) {
                    if r.id == model.currentId {
                        model.toggle()
                    } else {
                        model.switchTo(r, andStart: true)
                    }
                }
                .tag(r.id)
                .listRowSeparator(.hidden)
                .contextMenu {
                    let running = r.id == model.currentId && model.live.isRunning
                    Button(running ? "Pause" : "Start") {
                        if r.id == model.currentId { model.toggle() } else { model.switchTo(r, andStart: true) }
                    }
                    Divider()
                    Button("Delete Timer", role: .destructive) { requestDelete(r) }
                }
            }
        }
        .listStyle(.inset)
        .scrollContentBackground(.hidden)
        .onDeleteCommand { requestDelete(model.live) }
        .frame(minHeight: 96)
        .disabled(model.pushing)
    }

    // Takes its own layout space below the list, so it never covers a row.
    private func undoFooter(_ message: String) -> some View {
        HStack(spacing: 10) {
            Text(message)
                .lineLimit(2)
                .frame(maxWidth: .infinity, alignment: .leading)
            if model.canUndo {
                Button("Undo") { model.undo() }
                    .disabled(model.pushing)
            }
        }
        .font(.callout)
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .glassEffect(.regular, in: .rect(cornerRadius: 18))
        .padding(.horizontal, 20)
        .padding(.top, 6)
        .padding(.bottom, 14)
    }

    /// Unsubmitted time gets a prompt; a bare setup just goes (Undo covers it).
    private func requestDelete(_ d: TimerDraft) {
        if d.elapsed(at: model.now) >= 1 { confirmDelete = d } else { model.removeTimer(d) }
    }

    private func pushTapped() {
        // ⌘↩ while the notes editor is open: close it, save, then push on the next turn so the
        // closing popover can't swallow a confirmation dialog. Same path whichever window got ⌘↩.
        if editingNotes {
            editingNotes = false
            model.persist()
            Task { @MainActor in pushTapped() }
            return
        }
        if let why = model.canPush(confirmingUncertain: true) {
            model.pushError = why
            return
        }
        if model.live.pushUncertain == true {
            confirmUncertainPush = true
            return
        }
        // Rounding turns a stray couple of seconds into a full billed increment — confirm first.
        if model.elapsed < 60 {
            confirmTinyPush = true
            return
        }
        Task { await model.push() }
    }

    private func syncQueryFromLive() {
        query = model.pairLabel(for: model.live) ?? ""
    }
}

// MARK: - View bindings (kept on the model so the regression suite exercises the same code)

extension AppModel {
    /// The notes editor's binding: every edit saves, exactly as the inline editor did.
    var noteBinding: Binding<String> {
        Binding(get: { self.live.note }, set: { self.live.note = $0; self.persist() })
    }

    /// List selection never writes `currentId`; it goes through `switchTo`, which pauses a running timer.
    var timerSelection: Binding<UUID?> {
        Binding(get: { self.currentId }, set: { id in
            guard let id, let target = self.timers.first(where: { $0.id == id }) else { return }
            self.switchTo(target)
        })
    }

    /// A picked suggestion selects exactly one client/project pair; anything ambiguous selects nothing.
    @discardableResult
    func selectProject(completion: String) -> Bool {
        guard let pair = projectPair(forCompletion: completion, in: catalog) else { return false }
        guard live.clientId != pair.clientId || live.projectId != pair.projectId else { return true }
        live.clientId = pair.clientId
        live.projectId = pair.projectId
        persist()
        return true
    }
}

// MARK: - Clock

/// The clock is the window's focal point; no semantic text style is large enough.
private let clockSize: CGFloat = 44
private let clockFont = Font.system(size: clockSize, weight: .light).monospacedDigit()
private let clockDigitWidth = ("0" as NSString).size(withAttributes: [
    .font: NSFont.monospacedDigitSystemFont(ofSize: clockSize, weight: .light)]).width

/// One layout for both states: borderless fields while paused, the same glyphs as text while running.
struct ClockFace: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        let p = elapsedParts(model.elapsed)
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            if model.live.isRunning {
                Text(String(p.hours))
                colon
                Text(String(format: "%02d", p.minutes))
                colon
                Text(String(format: "%02d", p.seconds))
            } else {
                TimeUnitField(value: $model.editHours, upperBound: 999, unit: "h")
                colon
                TimeUnitField(value: $model.editMinutes, upperBound: 59, unit: "m")
                colon
                TimeUnitField(value: $model.editSeconds, upperBound: 59, unit: "s")
            }
        }
        .font(clockFont)
        .lineLimit(1)
        .fixedSize()
        .accessibilityElement(children: model.live.isRunning ? .ignore : .contain)
        .accessibilityLabel(model.live.isRunning ? "Elapsed time" : "Clock")
        .accessibilityValue(model.live.isRunning ? formatHMS(model.elapsed) : "")
    }

    private var colon: some View {
        Text(":").foregroundStyle(.tertiary).accessibilityHidden(true)
    }
}

struct TimeUnitField: View {
    @Binding var value: Int
    let upperBound: Int
    let unit: String
    @FocusState private var focused: Bool
    @State private var draft = ""

    private var name: String { ["h": "Hours", "m": "Minutes", "s": "Seconds"][unit] ?? unit }

    var body: some View {
        TextField("0", text: $draft)
            .accessibilityLabel(name)
            .focused($focused)
            .font(clockFont)
            .textFieldStyle(.plain)
            .multilineTextAlignment(.trailing)
            // As wide as its digits, so the paused clock lines up with the running one.
            .frame(width: clockDigitWidth * CGFloat(max(unit == "h" ? 1 : 2, draft.count)) + 2)
            .help("Click to edit \(name.lowercased())")
            .onChange(of: draft) { _, new in
                let cleaned = new.filter(\.isNumber)
                let n = timeUnitValue(cleaned, current: value, upperBound: upperBound)
                value = n
                // Keep the visible text in range too, not just the stored value.
                if cleaned != new || (Int(cleaned) ?? 0) != n {
                    draft = cleaned.isEmpty ? "" : String(n)
                }
            }
            .onChange(of: focused) { _, on in
                draft = on ? (value == 0 ? "" : String(value)) : padded
            }
            .onAppear { draft = padded }
            .onChange(of: value) { _, newVal in
                let parsed = timeUnitValue(draft.filter(\.isNumber), current: newVal, upperBound: upperBound)
                if parsed != newVal {
                    // External change (timer switch, +, push, idle) — refresh even while
                    // focused, or the old timer's digits linger and can be committed
                    // into the new one.
                    draft = focused ? (newVal == 0 ? "" : String(newVal)) : padded
                } else if !focused {
                    draft = padded
                }
            }
    }

    private var padded: String { unit == "h" ? String(value) : String(format: "%02d", value) }
}

// MARK: - Client / project chooser

struct ClientProjectPicker: View {
    @EnvironmentObject var model: AppModel
    @Binding var query: String
    @FocusState private var focused: Bool

    private var currentLabel: String? { model.pairLabel(for: model.live) }

    /// A query still equal to the selected label means "browse everything".
    private var matches: [ProjectCompletion] {
        let q = query == currentLabel ? "" : query
        return Array(projectCompletions(model.catalog).filter {
            q.isEmpty || $0.label.range(of: q, options: [.caseInsensitive, .diacriticInsensitive]) != nil
        }.prefix(12))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
                TextField("Client / project", text: $query)
                    .textFieldStyle(.plain)
                    // One line always; without this it sometimes measured two lines tall when the window wasn't key.
                    .lineLimit(1)
                    .fixedSize(horizontal: false, vertical: true)
                    .focused($focused)
                    .textInputSuggestions(matches, id: \.projectId) { m in
                        Text(m.completion).textInputCompletion(m.completion)
                    }
                    .onChange(of: query) { _, new in
                        // Only a pick selects: the view's own writes of the current label must never re-select,
                        // or a timer whose project moved to another client silently switches projects.
                        if new != currentLabel, model.selectProject(completion: new) { query = currentLabel ?? "" }
                    }
                    .onChange(of: focused) { _, on in
                        // Leaving the field drops a half-typed search instead of showing it as the selection.
                        if !on { query = currentLabel ?? "" }
                    }
                    .onExitCommand { focused = false }
                    .accessibilityLabel("Client and project")
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .glassEffect(.regular.interactive(), in: .capsule)
            // Switching timers must dismiss the suggestion menu.
            .onChange(of: model.live.id) { _, _ in focused = false }

            if !model.selectionLabel(for: model.live).isEmpty, query != currentLabel {
                Text("Selected: \(model.selectionLabel(for: model.live))")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 14)
            } else if focused, !query.isEmpty, query != currentLabel, matches.isEmpty {
                Text("No matching projects")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 14)
            }
        }
    }
}

// MARK: - Notes

/// A one-line pill on the window; the full editor pops out above it.
struct NotesField: View {
    @EnvironmentObject var model: AppModel
    @Binding var editing: Bool
    let onPush: () -> Void

    var body: some View {
        let preview = notesPreview(model.live.note)
        Button {
            editing = true
        } label: {
            HStack(spacing: 8) {
                Text(preview.firstLine.isEmpty ? "Notes" : preview.firstLine)
                    .foregroundStyle(preview.firstLine.isEmpty ? Color(nsColor: .placeholderTextColor) : .primary)
                    .lineLimit(1)
                Spacer(minLength: 0)
                if preview.lines > 1 {
                    Text("\(preview.lines) lines")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                }
                Image(systemName: "square.and.pencil")
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 9)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.interactive(), in: .capsule)
        .popover(isPresented: $editing, arrowEdge: .bottom) {
            NotesEditor(push: onPush)
        }
        .help("Edit notes")
        .accessibilityLabel("Notes")
        .accessibilityValue(model.live.note.isEmpty ? "Empty" : preview.firstLine)
        .accessibilityHint("Opens the notes editor")
        // The editor belongs to one timer; switching timers closes it.
        .onChange(of: model.currentId) { _, _ in editing = false }
    }
}

struct NotesEditor: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.dismiss) private var dismiss
    let push: () -> Void
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text("Notes").font(.headline)
                Text(model.label(for: model.live))
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                Spacer()
                Text("⌘↩")
                    .font(.caption2)
                    .foregroundStyle(.tertiary)
                // ⌘↩ pushes here as in the window; plain Return stays a new line in the editor.
                Button("Push", systemImage: "arrow.up", action: push)
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(model.pushing)
                    .help("Close notes and push (⌘↩)")
                    .accessibilityLabel("Push hours")
                Button("Done") { dismiss() }
            }
            .controlSize(.small)
            // Real editor: Return inserts a newline, content scrolls past what fits.
            TextEditor(text: model.noteBinding)
                .font(.body)
                .focused($focused)
                .onAppear { focused = true }
                .frame(width: 440, height: 420) // about 25 lines of body text
                .overlay(alignment: .topLeading) {
                    if model.live.note.isEmpty {
                        Text("Notes")
                            .foregroundStyle(Color(nsColor: .placeholderTextColor))
                            .padding(.horizontal, 5)
                            .allowsHitTesting(false)
                            .accessibilityHidden(true)
                    }
                }
                .onKeyPress(.escape) {
                    dismiss()
                    return .handled
                }
                .help("Tab inserts a tab character; press ⌃Tab to move focus out")
                .accessibilityLabel("Notes")
                .accessibilityHint("Press Escape or Done to close the editor")
        }
        .padding(16)
    }
}

// MARK: - Timer rows

struct TimerRow: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.backgroundProminence) private var prominence
    let timer: TimerDraft
    let onPlay: () -> Void

    var body: some View {
        let isCurrent = timer.id == model.currentId
        let running = isCurrent && model.live.isRunning
        let banked = timer.elapsed(at: model.now)
        let pushed = todayTotal(model.pushLog, on: model.now, clientId: timer.clientId, projectId: timer.projectId)
        let title = model.label(for: timer)
        let client = model.catalog.clients.first { $0.id == timer.clientId }?.displayName ?? "No client yet"
        let note = notesPreview(timer.note).firstLine
        let subtitle = note.isEmpty ? client : "\(client) · \(note)"
        // Accent green reads poorly on a selected row; the selection colours win there.
        let liveStyle = running && prominence != .increased ? AnyShapeStyle(.green) : AnyShapeStyle(.secondary)
        HStack(spacing: 10) {
            Button(running ? "Pause \(title)" : (isCurrent ? "Start \(title)" : "Switch to \(title) and start"),
                   systemImage: running ? "pause.circle.fill" : "play.circle",
                   action: onPlay)
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
                .font(.title2)
                .foregroundStyle(liveStyle)
                .help(isCurrent ? "Start or pause this timer" : "Switch to this timer and start it")
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.body.weight(.medium)).lineLimit(1)
                Text(subtitle).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 8)
            if banked >= 1 {
                Text(formatHMS(banked))
                    .font(.callout)
                    .monospacedDigit()
                    .foregroundStyle(liveStyle)
                    .accessibilityLabel("\(formatHMS(banked)) on the clock")
            } else if pushed >= 1 {
                Label(formatHM(pushed), systemImage: "checkmark")
                    .font(.callout)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                    .help("Pushed today")
                    .accessibilityLabel("\(formatHM(pushed)) pushed today")
            }
        }
        .padding(.vertical, 3)
    }
}
