import AppKit
import Combine
import SwiftUI

enum StatusItemClickAction: Equatable {
    case togglePanel
    case showMenu
}

/// Left click toggles the attached panel; right click and Control-click open the classic menu.
func statusItemClickAction(eventType: NSEvent.EventType?, modifierFlags: NSEvent.ModifierFlags) -> StatusItemClickAction {
    guard let eventType else { return .togglePanel }
    if eventType == .rightMouseDown || eventType == .rightMouseUp {
        return .showMenu
    }
    if (eventType == .leftMouseDown || eventType == .leftMouseUp) && modifierFlags.contains(.control) {
        return .showMenu
    }
    return .togglePanel
}

final class MenuBarPopover: NSPopover {
    var onCancel: (() -> Void)?

    override func cancelOperation(_ sender: Any?) {
        if let onCancel {
            onCancel()
        } else {
            performClose(sender)
        }
    }
}

/// The full window's content: the SwiftUI view bare (Solid) or inside Liquid Glass like the panel's (Glass).
@MainActor
final class WindowContentController: NSViewController {
    let hosting: NSView
    private(set) var look: Theme?

    init(hosting: NSView) {
        self.hosting = hosting
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    override func loadView() {
        view = NSView(frame: NSRect(x: 0, y: 0, width: 480, height: 560))
    }

    func apply(_ newLook: Theme) {
        guard newLook != look else { return }
        look = newLook
        let top: NSView
        if newLook == .glass {
            let glass = NSGlassEffectView()
            glass.contentView = hosting // moves the hosting view out of the old container
            top = glass
        } else {
            hosting.removeFromSuperview()
            top = hosting
        }
        view.subviews.forEach { $0.removeFromSuperview() }
        view.addSubview(top)
        // Pin with constraints: NSGlassEffectView turns off its content's autoresizing and leaves it off, so in
        // Solid a frame set here went stale when the window resized and the content slid under the title bar.
        top.translatesAutoresizingMaskIntoConstraints = false
        NSLayoutConstraint.activate([
            top.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            top.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            top.topAnchor.constraint(equalTo: view.topAnchor),
            top.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        guard let w = view.window else { return }
        let glass = newLook == .glass
        let frame = w.frame // switching looks changes the title bar style, which would resize the window
        w.isOpaque = !glass
        w.backgroundColor = glass ? .clear : .windowBackgroundColor
        w.titlebarAppearsTransparent = glass
        if glass { w.styleMask.insert(.fullSizeContentView) } else { w.styleMask.remove(.fullSizeContentView) }
        w.setFrame(frame, display: true)
        // The SwiftUI minimum (440 × 500) below the title bar, which Glass draws content under.
        let underTitleBar = w.contentRect(forFrameRect: w.frame).height - w.contentLayoutRect.height
        w.contentMinSize = NSSize(width: 440, height: 500 + max(0, underTitleBar))
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    static var shared: AppDelegate?
    private(set) var statusItem: NSStatusItem!
    private(set) var statusMenu: NSMenu!
    private(set) var popover: NSPopover!
    private var window: NSWindow?
    var isWindowVisible: Bool { window?.isVisible ?? false }
    private var themeObserver: AnyCancellable?
    private var colorModeObserver: AnyCancellable?
    private let hotKeys: [ShortcutAction: HotKey] = [.panel: HotKey(), .toggle: HotKey()]
    private var globalMouseMonitor: Any?
    private var localMouseMonitor: Any?
    @MainActor
    private var model: AppModel { AppModel.shared }

    func applicationDidFinishLaunching(_ notification: Notification) {
        Self.shared = self
        Updates.shared.start()
        installMainMenu()
        installStatusItems()

        Task { @MainActor in
            refreshStatus()
            colorModeObserver = model.$colorMode.sink { mode in self.applyColorMode(mode) }
            for (action, combo) in model.shortcuts {
                do { try hotKeys[action]?.register(keyCode: combo.code, modifiers: combo.modifiers) }
                catch { model.hotKeyError = "\(action.title): \(error.localizedDescription)" }
            }
        }

        for (action, hotKey) in hotKeys {
            hotKey.onPress = { [weak self] in
                Task { @MainActor in self?.runShortcut(action) }
            }
        }
    }

    /// Set while Settings records a shortcut: a combo Meantime already holds is taken by macOS before Settings sees
    /// the key, so its press is handed to the recorder instead of running.
    @MainActor var shortcutRecorder: ((KeyCombo) -> Void)?

    @MainActor
    func runShortcut(_ action: ShortcutAction) {
        if let record = shortcutRecorder, let combo = model.shortcuts[action] { return record(combo) }
        switch action {
        case .toggle: model.toggle()
        case .panel: statusItemIsVisible ? togglePanel() : presentWindow()
        }
    }

    /// False when macOS hides the menu bar item, as behind the notch on a full menu bar: a panel has nothing to hang from.
    @MainActor
    private var statusItemIsVisible: Bool {
        guard let window = statusItem?.button?.window, window.occlusionState.contains(.visible),
              let screen = window.screen else { return false }
        return Self.menuBarItemShows(center: NSPoint(x: window.frame.midX, y: window.frame.midY),
                                     beside: (screen.auxiliaryTopLeftArea, screen.auxiliaryTopRightArea),
                                     rightToLeft: NSApp.userInterfaceLayoutDirection == .rightToLeft)
    }

    /// On a screen with a notch, menu bar items show only on the side away from the app menus; ones that don't fit
    /// are moved to the other side of the notch, under the app menus, where nothing draws them.
    nonisolated static func menuBarItemShows(center: NSPoint, beside notch: (left: NSRect?, right: NSRect?),
                                             rightToLeft: Bool) -> Bool {
        guard notch.left != nil || notch.right != nil else { return true }
        return (rightToLeft ? notch.left : notch.right)?.contains(center) ?? false
    }

    @MainActor
    func installStatusItems() {
        // One item: play/pause glyph + clock. Left click opens the timer panel attached under the
        // clock; right click and Control-click open the menu.
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        statusItem.autosaveName = "MeantimeReadout"
        if let button = statusItem.button {
            button.imagePosition = .imageLeading
            button.target = self
            button.action = #selector(statusItemClicked(_:))
            button.sendAction(on: [.leftMouseUp, .rightMouseUp])
        }

        let menu = NSMenu()
        menu.delegate = self
        statusMenu = menu

        let pop = MenuBarPopover()
        pop.behavior = .applicationDefined
        pop.animates = true
        pop.contentSize = NSSize(width: 480, height: 560)
        pop.delegate = self
        pop.onCancel = { [weak self] in
            Task { @MainActor in self?.closePanel() }
        }
        popover = pop

        refreshStatus()
    }

    @MainActor @objc private func statusItemClicked(_ sender: Any?) {
        let event = NSApp.currentEvent
        switch statusItemClickAction(eventType: event?.type, modifierFlags: event?.modifierFlags ?? []) {
        case .togglePanel:
            togglePanel()
        case .showMenu:
            showStatusMenu()
        }
    }

    // MARK: Panel

    @MainActor
    func togglePanel() {
        if popover?.isShown == true {
            closePanel()
        } else {
            showPanel()
        }
    }

    @MainActor
    private func applyColorMode(_ mode: ColorMode) {
        let appearance: NSAppearance? = switch mode {
        case .system: nil
        case .light: NSAppearance(named: .aqua)
        case .dark: NSAppearance(named: .darkAqua)
        }
        NSApp.appearance = appearance
        popover?.appearance = appearance // nil (System): the panel follows the menu bar, as before
    }

    @MainActor
    func showPanel() {
        // A push from the panel could leave the window asking to bill the same time again, also while it is
        // minimized or hidden.
        if window?.attachedSheet != nil { return presentWindow() }
        guard let button = statusItem?.button, button.window != nil else { return }
        let panelView = MainView(
            presentation: .panel(
                onOpenWindow: { [weak self] in self?.presentWindow() },
                onOpenSettings: { [weak self] in self?.presentWindow(openSettings: true) },
                onClose: { [weak self] in self?.closePanel() }
            )
        ).environmentObject(model)
        let hosting = NSHostingController(rootView: panelView)
        hosting.sizingOptions = []
        // Solid: the content reaches into the popover's glass margin, so its opaque background covers that too, and
        // the size grows by the margin to keep 480 × 560 for the content inside it.
        let solid = model.theme == .solid
        let margin: CGFloat = solid ? 13 : 0 // shortcut: AppKit's popover margin as measured on macOS 26; re-measure if a macOS changes it
        let size = NSSize(width: 480 + 2 * margin, height: 560 + 2 * margin)
        hosting.view.setFrameSize(size) // a full-size popover takes its size from this view, and collapsed without it
        popover.hasFullSizeContent = solid
        popover.contentViewController = hosting
        popover.contentSize = size

        // Show the popover on the current Space first so activating doesn't drag the user to an
        // already-open full window on another Space, while staying .accessory (no Dock icon).
        let preferredEdge: NSRectEdge = button.isFlipped ? .maxY : .minY
        popover.show(relativeTo: button.bounds, of: button, preferredEdge: preferredEdge)
        NSApp.activate()
        if let popWindow = hosting.view.window {
            popWindow.makeKey()
            // Keep the clock digits and client search unfocused until the user clicks into them.
            popWindow.makeFirstResponder(hosting.view)
        }
        installPanelDismissObservers()
    }

    @MainActor
    func closePanel() {
        removePanelDismissObservers()
        guard popover?.isShown == true else { return }
        if let popWindow = popover.contentViewController?.view.window,
           let sheet = popWindow.attachedSheet {
            popWindow.endSheet(sheet, returnCode: .cancel)
        }
        popover.close()
    }

    @MainActor
    private func showStatusMenu() {
        closePanel()
        guard let button = statusItem?.button else { return }
        statusItem.menu = statusMenu
        button.performClick(nil)
        statusItem.menu = nil
    }

    @MainActor
    func applicationDidResignActive(_ notification: Notification) {
        closePanel()
    }

    @MainActor
    private func installPanelDismissObservers() {
        removePanelDismissObservers()
        globalMouseMonitor = NSEvent.addGlobalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]
        ) { [weak self] _ in
            Task { @MainActor in self?.closePanel() }
        }
        localMouseMonitor = NSEvent.addLocalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown]
        ) { [weak self] event in
            if let self, let mainWindow = self.window,
               event.window === mainWindow || event.window?.sheetParent === mainWindow {
                self.closePanel()
            }
            return event
        }
    }

    @MainActor
    private func removePanelDismissObservers() {
        if let monitor = globalMouseMonitor {
            NSEvent.removeMonitor(monitor)
            globalMouseMonitor = nil
        }
        if let monitor = localMouseMonitor {
            NSEvent.removeMonitor(monitor)
            localMouseMonitor = nil
        }
    }

    @MainActor
    func refreshStatus() {
        guard let button = statusItem?.button else { return }
        let menuTitle = model.menuTitle
        let toolTip = model.statusToolTip
        let state = model.live.isRunning ? "Timer running" : "Timer paused"
        guard button.title != " " + menuTitle || button.toolTip != toolTip
                || button.image?.accessibilityDescription != state else { return }
        let title = NSMutableAttributedString(string: " " + menuTitle, attributes: [
            .font: NSFont.monospacedDigitSystemFont(ofSize: NSFont.menuBarFont(ofSize: 0).pointSize, weight: .regular),
            .foregroundColor: NSColor.labelColor
        ])
        if model.live.isRunning {
            title.addAttribute(.foregroundColor, value: NSColor.systemRed, range: NSRange(location: 0, length: title.length))
        }
        button.attributedTitle = title
        button.image = NSImage(systemSymbolName: model.live.isRunning ? "pause.fill" : "play.fill", accessibilityDescription: state)
        button.setAccessibilityLabel("\(state), \(menuTitle)")
        button.toolTip = toolTip
    }

    // Finder / Spotlight / `open -a Meantime` on the running process → show the window.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        Task { @MainActor in presentWindow() }
        return false
    }

    @MainActor
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard model.prepareToQuit() else {
            presentWindow()
            return .terminateCancel
        }
        return .terminateNow
    }

    @MainActor
    func changeHotKey(_ action: ShortcutAction, to combo: KeyCombo) throws {
        if let other = model.shortcuts.first(where: {
            $0.key != action && $0.value.code == combo.code && $0.value.modifiers == combo.modifiers
        }) {
            throw FBError.message("\(combo.label) is already the shortcut for \(other.key.title).")
        }
        try hotKeys[action]?.register(keyCode: combo.code, modifiers: combo.modifiers)
        model.shortcuts[action] = combo
        model.hotKeyError = nil
        model.persist()
    }

    @MainActor
    func clearHotKey(_ action: ShortcutAction) {
        hotKeys[action]?.unregister()
        model.shortcuts[action] = nil
        model.hotKeyError = nil
        model.persist()
    }

    // MARK: Window

    @MainActor
    func presentWindow(stealFocus: Bool = true, openSettings: Bool = false) {
        closePanel()
        if stealFocus {
            NSApp.setActivationPolicy(.regular)
            NSApp.activate(ignoringOtherApps: true)
        }
        if window == nil {
            let hosting = NSHostingView(rootView: MainView().environmentObject(model))
            hosting.sceneBridgingOptions = [.title, .toolbars] // title carries the "pushed today" subtitle
            hosting.sizingOptions = [] // the container sets the window's minimum size
            let content = WindowContentController(hosting: hosting)
            let w = NSWindow(contentViewController: content)
            w.title = "Meantime"
            w.styleMask = [.titled, .closable, .miniaturizable, .resizable]
            w.setContentSize(NSSize(width: 480, height: 560))
            w.isReleasedWhenClosed = false
            w.delegate = self
            window = w
            content.apply(model.theme)
            themeObserver = model.$theme.dropFirst().sink { [weak content] look in content?.apply(look) }
        }
        let opening = window?.isVisible != true
        if stealFocus {
            window?.makeKeyAndOrderFront(nil)
        } else {
            window?.orderFrontRegardless()
        }
        if opening, let w = window {
            // Open with no field focused, as the panel does: AppKit focuses the hours field on every open,
            // which empties to its gray placeholder "0" and draws it clipped behind the colon.
            w.makeFirstResponder((w.contentViewController as? WindowContentController)?.hosting)
        }
        if openSettings {
            // Defer one turn so a freshly created window is onscreen before .sheet flips false → true.
            Task { @MainActor in
                NotificationCenter.default.post(name: .meantimeOpenSettings, object: nil)
            }
        }
    }

    @objc private func openFromMenu() {
        Task { @MainActor in presentWindow() }
    }

    @objc private func newTimerFromMenu() {
        Task { @MainActor in model.newTimer() }
    }

    @objc private func nextTimerFromMenu() {
        Task { @MainActor in model.switchToNext() }
    }

    @objc private func previousTimerFromMenu() {
        Task { @MainActor in model.switchToPrevious() }
    }

    @MainActor @objc private func toggleFromMenu() {
        model.toggle()
    }

    private func installMainMenu() {
        let main = NSMenu()

        let appMenu = NSMenu()
        appMenu.addItem(withTitle: "About Meantime", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        if let updates = Updates.shared.menuItem() { appMenu.addItem(updates) }
        appMenu.addItem(.separator())
        appMenu.addItem(withTitle: "Hide Meantime", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        appMenu.addItem(withTitle: "Quit Meantime", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let appItem = NSMenuItem()
        appItem.submenu = appMenu
        main.addItem(appItem)

        let file = NSMenu(title: "File")
        let newTimer = NSMenuItem(title: "New Timer", action: #selector(newTimerFromMenu), keyEquivalent: "n")
        newTimer.target = self
        file.addItem(newTimer)
        let nextTimer = NSMenuItem(title: "Next Timer", action: #selector(nextTimerFromMenu), keyEquivalent: "]")
        nextTimer.target = self
        file.addItem(nextTimer)
        let prevTimer = NSMenuItem(title: "Previous Timer", action: #selector(previousTimerFromMenu), keyEquivalent: "[")
        prevTimer.target = self
        file.addItem(prevTimer)
        file.addItem(.separator())
        file.addItem(withTitle: "Close Window", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        let fileItem = NSMenuItem()
        fileItem.submenu = file
        main.addItem(fileItem)

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
        edit.addItem(.separator())
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        let editItem = NSMenuItem()
        editItem.submenu = edit
        main.addItem(editItem)

        NSApp.mainMenu = main
    }

}

extension AppDelegate: NSMenuDelegate {
    // Rebuilt on every open so the info lines and Start/Pause are current.
    // macOS 27 rarely shows status-item tooltips; the same info leads the menu.
    @MainActor func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        menu.autoenablesItems = false
        let toggleItem = NSMenuItem(title: model.live.isRunning ? "Pause timer" : "Start timer", action: #selector(toggleFromMenu), keyEquivalent: "")
        toggleItem.target = self
        toggleItem.isEnabled = !model.pushing
        menu.addItem(toggleItem)
        menu.addItem(.separator())
        for line in model.statusToolTip.split(separator: "\n") {
            let info = NSMenuItem(title: String(line), action: nil, keyEquivalent: "")
            info.isEnabled = false
            menu.addItem(info)
        }
        menu.addItem(.separator())
        let openItem = NSMenuItem(title: "Open Meantime", action: #selector(openFromMenu), keyEquivalent: "")
        openItem.target = self
        menu.addItem(openItem)
        menu.addItem(.separator())
        if let updates = Updates.shared.menuItem() { menu.addItem(updates) }
        menu.addItem(withTitle: "Quit Meantime", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    }

    @MainActor func menuDidClose(_ menu: NSMenu) {
        if statusItem?.menu === menu {
            statusItem.menu = nil
        }
    }
}

extension AppDelegate: NSPopoverDelegate {
    @MainActor func popoverDidClose(_ notification: Notification) {
        removePanelDismissObservers()
        if !popover.isShown {
            popover.contentViewController = nil
        }
    }
}

extension AppDelegate: NSWindowDelegate {
    func windowWillClose(_ notification: Notification) {
        // While an update alert is up, Updates puts Meantime back in the background when its session ends
        if !Updates.shared.isShowingUpdate { NSApp.setActivationPolicy(.accessory) }
    }
}
