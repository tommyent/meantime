import AppKit

/// Stands in for Sources/Updates.swift in the test copies (check.py, render-undo.py), which build without Sparkle
/// so a test run needs no download. The test apps never start an updater.
final class Updates {
    static let shared = Updates()
    var isShowingUpdate: Bool { false }
    func start() {}
    func menuItem() -> NSMenuItem? { nil }
}
