import ServiceManagement
import SwiftUI

struct SettingsView: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.dismiss) var dismiss
    @Environment(\.scenePhase) private var scenePhase

    @State private var clientId = ""
    @State private var clientSecret = ""
    @State private var code = ""
    @State private var banner: String?
    @State private var bannerIsError = false
    @State private var busy = false
    @State private var waitingForBrowser = false
    @State private var loopback = LoopbackOAuth()
    @State private var confirmLogout = false
    @State private var recordingShortcut = false
    @State private var recordMonitor: Any?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("FreshBooks").font(.headline)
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

            HStack {
                Text("Toggle shortcut:")
                Text(model.hotKeyLabel)
                    .font(.system(.body, design: .monospaced))
                Button(recordingShortcut ? "Press keys… (Esc cancels)" : "Change") {
                    recordingShortcut ? stopRecordingShortcut() : startRecordingShortcut()
                }
                .controlSize(.small)
            }

            if let error = model.hotKeyError {
                Text(error).font(.callout).foregroundStyle(.red)
            }

            Toggle("Launch at login", isOn: Binding(
                get: { model.launchAtLogin }, set: { model.setLaunchAtLogin($0) }
            ))
            if let error = model.loginItemError {
                Text(error).font(.callout).foregroundStyle(.red)
            }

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
        .padding(20)
        .frame(width: 520)
        .onAppear {
            model.refreshLoginItem()
            clientId = Secrets.read(account: "clientId") ?? ""
            clientSecret = Secrets.read(account: "clientSecret") ?? ""
        }
        .onChange(of: scenePhase) { _, phase in
            if phase == .active { model.refreshLoginItem() }
        }
        .onDisappear {
            loopback.stop()
            stopRecordingShortcut()
        }
    }

    private var roundCaption: String {
        let base = "Only the time sent to FreshBooks is rounded — the clock on screen stays exact."
        guard model.roundMinutes > 0 else {
            return "FreshBooks rounds to the nearest whole minute. Under 30 seconds cannot be submitted. The clock stays exact."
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
                Text(model.accountLabel.isEmpty ? "Signed in" : "Signed in as \(model.accountLabel)")
                Text(catalogSummary)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            Button("Log out", role: .destructive) { confirmLogout = true }
                .disabled(model.pushing || model.pulling)
                .confirmationDialog("Log out of FreshBooks?", isPresented: $confirmLogout) {
                    Button("Log out", role: .destructive) {
                        loopback.stop()
                        do {
                            try model.logOut()
                            waitingForBrowser = false
                            code = ""
                            note("Logged out.", error: false)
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

    // MARK: Sign in

    private var hasCreds: Bool {
        !FreshBooks.scrub(clientId).isEmpty && !FreshBooks.scrub(clientSecret).isEmpty
    }

    @ViewBuilder
    private var signInBlock: some View {
        Text("In the FreshBooks developer app, Redirect URI must be exactly this HTTPS URL (http is rejected):")
            .font(.callout)
            .foregroundStyle(.secondary)
        HStack {
            Text(FreshBooks.redirectURI)
                .font(.system(.caption, design: .monospaced))
                .textSelection(.enabled)
            Button("Copy") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(FreshBooks.redirectURI, forType: .string)
            }
        }

        TextField("Client ID (64 characters)", text: $clientId)
            .font(.system(.body, design: .monospaced))
        countCaption(for: clientId)
        SecureField("Client Secret (64 characters)", text: $clientSecret)
        countCaption(for: clientSecret)

        Button(busy ? "Working…" : "Sign in with FreshBooks") { Task { await startSignIn() } }
            .disabled(!hasCreds || busy)
            .keyboardShortcut(.defaultAction)

        if waitingForBrowser {
            Text("After Allow, change https to http in the browser address bar and press Return, or paste the entire redirect URL below.")
                .font(.callout)
            TextField("Paste redirect URL", text: $code)
            Button(busy ? "Exchanging…" : "Finish with pasted URL") {
                guard let incoming = loopback.pastedCode(from: code) else {
                    note("Paste the entire redirect URL from this sign-in attempt, including code and state.", error: true)
                    return
                }
                Task { await exchange(incoming) }
            }
                .disabled(FreshBooks.scrub(code).isEmpty || busy)
        }
    }

    private func countCaption(for value: String) -> some View {
        let n = FreshBooks.scrub(value).count
        return Text("\(n) \(n == 1 ? "character" : "characters")")
            .font(.caption)
            .foregroundStyle(n == 64 ? Color.secondary : Color.orange)
    }

    private func startSignIn() async {
        guard !busy else { return }
        busy = true
        defer { busy = false }
        do {
            try await FreshBooks.shared.applyCredentials(id: clientId, secret: clientSecret)
            loopback.onCode = { incoming in
                Task { await exchange(incoming) }
            }
            let state = UUID().uuidString
            try await loopback.start(state: state)
            let url = try await FreshBooks.shared.authorizeURL(state: state)
            NSWorkspace.shared.open(url)
            waitingForBrowser = true
            note("Browser opened. Approve Meantime, then come back here.", error: false)
        } catch {
            loopback.stop()
            waitingForBrowser = false
            note(error.localizedDescription, error: true)
        }
    }

    private func exchange(_ raw: String) async {
        guard !busy else { return }
        busy = true
        loopback.stop()
        defer { busy = false }
        do {
            try await FreshBooks.shared.applyCredentials(id: clientId, secret: clientSecret)
            try await FreshBooks.shared.exchangeCode(raw)
            model.loggedIn = true
            waitingForBrowser = false
            code = ""
            loopback.stop()
            note("Signed in. Pulling clients and projects…", error: false)
            await model.pull()
            if let err = model.pullError {
                note("Signed in, but Pull failed: \(err)", error: true)
            } else {
                note("Signed in as \(model.accountLabel).", error: false)
            }
        } catch {
            waitingForBrowser = false
            note(error.localizedDescription, error: true)
        }
    }

    private func note(_ text: String, error: Bool) {
        banner = text
        bannerIsError = error
    }

    // MARK: Shortcut recorder

    private func startRecordingShortcut() {
        recordingShortcut = true
        recordMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            MainActor.assumeIsolated {
                defer { stopRecordingShortcut() }
                guard event.keyCode != 53 else { return } // Esc cancels
                let mods = HotKey.carbonModifiers(event.modifierFlags)
                // Require cmd/ctrl/opt so plain typing can't become the shortcut.
                guard mods & ~HotKey.shift != 0 else { return }
                do {
                    guard let delegate = AppDelegate.shared else { throw FBError.message("Meantime's shortcut handler isn't available. Reopen Meantime.") }
                    try delegate.changeHotKey(keyCode: UInt32(event.keyCode), modifiers: mods,
                                              label: HotKey.label(modifiers: mods, key: event.charactersIgnoringModifiers ?? "?"))
                } catch {
                    model.hotKeyError = error.localizedDescription
                }
            }
            return nil
        }
    }

    private func stopRecordingShortcut() {
        recordingShortcut = false
        if let m = recordMonitor {
            NSEvent.removeMonitor(m)
            recordMonitor = nil
        }
    }
}
