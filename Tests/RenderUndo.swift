import AppKit
import Foundation
import SwiftUI

// The copied production networking is redirected here by render-undo.py.
enum OffscreenNetwork {
    static let session: URLSession = {
        let configuration = URLSessionConfiguration.ephemeral
        configuration.protocolClasses = [NoNetwork.self]
        return URLSession(configuration: configuration)
    }()
}

final class NoNetwork: URLProtocol {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() { preconditionFailure("Offscreen rendering must never use the network") }
    override func stopLoading() {}
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)

MainActor.assumeIsolated {
    precondition(CommandLine.arguments.count == 2)
    let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
    for (name, appearance, scheme) in [("light", NSAppearance.Name.aqua, ColorScheme.light),
                                       ("dark", .darkAqua, .dark)] {
        let model = AppModel()
        model.loggedIn = false
        model.idleMinutes = 0
        model.catalog = Catalog(clients: [FBClient(id: 1, organization: "Fixture client")],
                                projects: (1...9).map { FBProject(id: $0, title: "Project \($0) — timer row", clientId: 1) })
        model.timers = (1...9).map { index in
            var timer = TimerDraft()
            timer.clientId = 1
            timer.projectId = index
            timer.accumulated = index == 9 ? 900 : Double(index * 600)
            timer.note = "Underlying row \(index)"
            return timer
        }
        model.currentId = model.timers[0].id
        model.syncEditFromLive()
        model.removeTimer(model.timers[8])
        precondition(model.timers.count == 8 && model.canUndo && model.undoMessage != nil)

        let appearance = NSAppearance(named: appearance)!
        NSApp.appearance = appearance
        let host = NSHostingView(rootView: MainView().environmentObject(model)
            .background(Color(nsColor: .windowBackgroundColor)).environment(\.colorScheme, scheme))
        host.appearance = appearance
        host.frame = NSRect(x: 0, y: 0, width: 480, height: 560)
        let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = appearance
        window.contentView = host
        for _ in 0..<3 {
            host.layoutSubtreeIfNeeded()
            RunLoop.main.run(until: Date().addingTimeInterval(0.1))
        }
        precondition(!window.isVisible, "The rendering window must never be shown")
        guard let bitmap = host.bitmapImageRepForCachingDisplay(in: host.bounds) else {
            preconditionFailure("Could not allocate the offscreen bitmap")
        }
        appearance.performAsCurrentDrawingAppearance {
            host.display()
            host.cacheDisplay(in: host.bounds, to: bitmap)
        }
        guard let png = bitmap.representation(using: .png, properties: [:]) else {
            preconditionFailure("Could not encode the offscreen render")
        }
        precondition(bitmap.pixelsWide >= 480 && bitmap.pixelsHigh >= 560 && png.count > 10_000)
        try! png.write(to: output.appendingPathComponent("undo-\(name).png"))
        precondition(!window.isVisible && model.canUndo)
        print("PASS: \(name) MainView with eight timers and Undo captured offscreen via NSHostingView.cacheDisplay")
        window.contentView = nil
        window.close()
    }
}
