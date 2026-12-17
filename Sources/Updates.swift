import AppKit
import Sparkle

/// Sparkle's standard updater: the feed and the public key are in Info.plist, and Sparkle asks on the second launch
/// whether to check automatically. Meantime has no Dock icon until its window opens, so a scheduled update alert
/// would open behind other windows; while one is up Meantime joins the Dock with a badge (Sparkle's gentle reminders
/// for background apps).
final class Updates: NSObject, SPUStandardUserDriverDelegate {
    static let shared = Updates()
    private var controller: SPUStandardUpdaterController?
    /// From an update alert until its session ends: Meantime keeps its Dock icon meanwhile, window or not.
    private(set) var isShowingUpdate = false

    /// Starts Sparkle in the app bundle only: a bare binary from `swift build` has no feed or key.
    func start() {
        guard controller == nil, Bundle.main.bundleURL.pathExtension == "app" else { return }
        controller = SPUStandardUpdaterController(startingUpdater: true, updaterDelegate: nil, userDriverDelegate: self)
    }

    /// "Check for Updates…", or nil while Sparkle isn't running. Sparkle disables it while a check is under way.
    func menuItem() -> NSMenuItem? {
        guard let controller else { return nil }
        let item = NSMenuItem(title: "Check for Updates…",
                              action: #selector(SPUStandardUpdaterController.checkForUpdates(_:)), keyEquivalent: "")
        item.target = controller
        item.isEnabled = controller.updater.canCheckForUpdates   // for the status menu, which doesn't validate its items
        return item
    }

    var supportsGentleScheduledUpdateReminders: Bool { true }

    func standardUserDriverWillHandleShowingUpdate(_ handleShowingUpdate: Bool, forUpdate update: SUAppcastItem,
                                                   state: SPUUserUpdateState) {
        isShowingUpdate = true
        NSApp.setActivationPolicy(.regular)
        if !state.userInitiated { NSApp.dockTile.badgeLabel = "1" }
    }

    func standardUserDriverDidReceiveUserAttention(forUpdate update: SUAppcastItem) {
        NSApp.dockTile.badgeLabel = ""
    }

    func standardUserDriverWillFinishUpdateSession() {
        isShowingUpdate = false
        // The timer window keeps its Dock icon; closing it puts Meantime back in the background (AppDelegate).
        if !(AppDelegate.shared?.isWindowVisible ?? false) { NSApp.setActivationPolicy(.accessory) }
    }
}
