import ServiceManagement
import SwiftUI

struct SettingsView: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.dismiss) var dismiss
    @Environment(\.scenePhase) private var scenePhase

    @State private var server = ""
    @State private var token = ""
    @State private var banner: String?
    @State private var bannerIsError = false
    @State private var busy = false
    @State private var confirmLogout = false
    @State private var recordingShortcut: ShortcutAction?
    @State private var recordMonitor: Any?

    /// The tallest the scrolling part gets: the screen's usable height less room for the parent window's title bar
    /// and the footer, so Done stays on a short screen.
    private var maxFormHeight: CGFloat { max(200, (NSScreen.main?.visibleFrame.height ?? 800) - 180) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ScrollView {
                form.padding(20)
            }
            .scrollBounceBehavior(.basedOnSize)
            .frame(maxHeight: maxFormHeight)

            VStack(alignment: .leading, spacing: 12) {
                if let banner {
                    GroupBox {
                        Text(banner)
                            .font(.callout)
                            .foregroundStyle(bannerIsError ? Color.red : Color.primary)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .textSelection(.enabled)
                    }
                }
                HStack {
                    Spacer()
                    Button("Done") { dismiss() }
                        .keyboardShortcut(.cancelAction)
                }
            }
            .padding([.horizontal, .bottom], 20)
        }
        .frame(width: 520)
        // Take the form's full height, up to maxFormHeight: unsized, the sheet cuts its help text to one line with "…".
        .fixedSize(horizontal: false, vertical: true)
        .onAppear {
            model.refreshLoginItem()
            server = Secrets.read(account: "server") ?? ""
        }
        .onChange(of: scenePhase) { _, phase in
            if phase == .active { model.refreshLoginItem() }
        }
        .onDisappear {
            stopRecordingShortcut()
        }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Freshbos").font(.headline)
            if model.loggedIn { signedInBlock } else { signInBlock }

            Divider()
            Text("Timer").font(.headline)

            Stepper(
                model.idleMinutes > 0 ? "Idle warning after \(Int(model.idleMinutes)) min" : "Idle warning off",
                value: $model.idleMinutes, in: 0...60, step: 1
            )
            .onChange(of: model.idleMinutes) { _, _ in model.persist() }

            Picker("Round on push", selection: $model.roundMinutes) {
                Text("No extra rounding").tag(0)
                Text("15 minutes").tag(15)
                Text("30 minutes").tag(30)
            }
            .onChange(of: model.roundMinutes) { _, _ in model.persist() }

            if model.roundMinutes > 0 {
                Picker("Direction", selection: $model.roundDirection) {
                    Text("Nearest").tag(RoundDirection.nearest)
                    Text("Always up").tag(RoundDirection.up)
                    Text("Always down").tag(RoundDirection.down)
                }
                .pickerStyle(.segmented)
                .onChange(of: model.roundDirection) { _, _ in model.persist() }
            }
            Text(roundCaption)
                .font(.caption)
                .foregroundStyle(.secondary)

            ForEach(ShortcutAction.allCases, id: \.self) { action in
                HStack {
                    Text("\(action.title):")
                    if let combo = model.shortcuts[action] {
                        Text(combo.label)
                            .font(.system(.body, design: .monospaced))
                    } else {
                        Text("None").foregroundStyle(.secondary)
                    }
                    Button(recordingShortcut == action ? "Press keys… (Esc cancels)" : (model.shortcuts[action] == nil ? "Set" : "Change")) {
                        recordingShortcut == action ? stopRecordingShortcut() : startRecordingShortcut(for: action)
                    }
                    .controlSize(.small)
                    if model.shortcuts[action] != nil && recordingShortcut != action {
                        Button("Clear") { AppDelegate.shared?.clearHotKey(action) }
                            .controlSize(.small)
                    }
                }
            }
            Text("Shortcuts work from any app. When the menu bar icon is hidden, the panel shortcut opens the window.")
                .font(.caption)
                .foregroundStyle(.secondary)

            if let error = model.hotKeyError {
                Text(error).font(.callout).foregroundStyle(.red)
            }

            Toggle("Launch at login", isOn: Binding(
                get: { model.launchAtLogin }, set: { model.setLaunchAtLogin($0) }
            ))
            if let error = model.loginItemError {
                Text(error).font(.callout).foregroundStyle(.red)
            }

            Divider()
            Text("Appearance").font(.headline)

            Picker("Theme", selection: $model.theme) {
                Text("Glass").tag(Theme.glass)
                Text("Solid").tag(Theme.solid)
            }
            .pickerStyle(.segmented)
            .onChange(of: model.theme) { _, _ in model.persist() }

            Picker("Mode", selection: $model.colorMode) {
                Text("System").tag(ColorMode.system)
                Text("Light").tag(ColorMode.light)
                Text("Dark").tag(ColorMode.dark)
            }
            .pickerStyle(.segmented)
            .onChange(of: model.colorMode) { _, _ in model.persist() }
            Text("Theme covers the window and the menu bar panel. System follows your Mac's light or dark setting.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private var roundCaption: String {
        let base = "Only the time sent to Freshbos is rounded — the clock on screen stays exact."
        guard model.roundMinutes > 0 else {
            return "Time is pushed to the nearest whole minute. Under 30 seconds cannot be submitted. The clock stays exact."
        }
        switch model.roundDirection {
        case .nearest: return base + " Under half an increment rounds up to one so you never push zero."
        case .up: return base + " Any time bills at least one increment."
        case .down: return base + " Time under one increment pushes as zero and is refused."
        }
    }

    // MARK: Signed in

    @ViewBuilder
    private var signedInBlock: some View {
        HStack(spacing: 8) {
            Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
            VStack(alignment: .leading, spacing: 1) {
                Text(model.accountLabel.isEmpty ? "Connected" : "Connected to \(model.accountLabel)")
                Text(catalogSummary)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("Disconnect", role: .destructive) { confirmLogout = true }
                .disabled(model.pushing || model.pulling)
                .confirmationDialog("Disconnect from Freshbos?", isPresented: $confirmLogout) {
                    Button("Disconnect", role: .destructive) {
                        do {
                            try model.logOut()
                            note("Disconnected. Your timers are kept.", error: false)
                        } catch {
                            note(error.localizedDescription, error: true)
                        }
                    }
                }
        }
    }

    private var catalogSummary: String {
        guard let pulled = model.catalog.pulledAt else { return "Catalog not pulled yet — use Pull in the toolbar." }
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .short
        let when = formatter.localizedString(for: pulled, relativeTo: Date())
        let clients = model.catalog.clients.count, projects = model.catalog.projects.count
        return "Catalog pulled \(when) · \(clients) \(clients == 1 ? "client" : "clients"), \(projects) \(projects == 1 ? "project" : "projects")"
    }

    // MARK: Connect

    @ViewBuilder
    private var signInBlock: some View {
        Text("In Freshbos, open Settings → AI Assistants & MCP → Personal Access Tokens and create a token for Meantime. Paste it here with your Freshbos address.")
            .font(.callout)
            .foregroundStyle(.secondary)
        TextField("Freshbos address, like https://books.example.com", text: $server)
        SecureField("Personal access token (fbos_…)", text: $token)
        Button(busy ? "Connecting…" : "Connect") { Task { await connect() } }
            .disabled(Freshbos.scrub(server).isEmpty || Freshbos.scrub(token).isEmpty || busy)
            .keyboardShortcut(.defaultAction)
    }

    private func connect() async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        do {
            try await model.connect(server: server, token: token)
            token = ""
            server = Secrets.read(account: "server") ?? server
            if let err = model.pullError {
                note("Connected, but Pull failed: \(err)", error: true)
            } else {
                note(model.accountLabel.isEmpty ? "Connected." : "Connected to \(model.accountLabel).", error: false)
            }
        } catch {
            note(error.localizedDescription, error: true)
        }
    }

    private func note(_ text: String, error: Bool) {
        banner = text
        bannerIsError = error
    }

    // MARK: Shortcut recorder

    private func startRecordingShortcut(for action: ShortcutAction) {
        stopRecordingShortcut()
        recordingShortcut = action
        AppDelegate.shared?.shortcutRecorder = { combo in record(combo, for: action) }
        recordMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            MainActor.assumeIsolated {
                let mods = HotKey.carbonModifiers(event.modifierFlags)
                // Esc cancels; require cmd/ctrl/opt so plain typing can't become the shortcut.
                guard event.keyCode != 53, mods & ~HotKey.shift != 0 else { return stopRecordingShortcut() }
                record(KeyCombo(code: UInt32(event.keyCode), modifiers: mods,
                                label: HotKey.label(modifiers: mods, key: HotKey.keyName(event))), for: action)
            }
            return nil
        }
    }

    private func record(_ combo: KeyCombo, for action: ShortcutAction) {
        defer { stopRecordingShortcut() }
        do {
            guard let delegate = AppDelegate.shared else { throw FBError.message("Meantime's shortcut handler isn't available. Reopen Meantime.") }
            try delegate.changeHotKey(action, to: combo)
        } catch {
            model.hotKeyError = error.localizedDescription
        }
    }

    private func stopRecordingShortcut() {
        recordingShortcut = nil
        AppDelegate.shared?.shortcutRecorder = nil
        if let m = recordMonitor {
            NSEvent.removeMonitor(m)
            recordMonitor = nil
        }
    }
}
