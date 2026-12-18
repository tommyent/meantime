import AppKit
import Carbon

/// What a global shortcut does; each has its own row in Settings.
enum ShortcutAction: CaseIterable {
    case panel, toggle

    var title: String {
        switch self {
        case .panel: "Open timer panel"
        case .toggle: "Start or pause timer"
        }
    }
}

struct KeyCombo: Equatable {
    var code: UInt32
    var modifiers: UInt32
    var label: String

    /// Saved for "no shortcut" in the old fields: 0.5.0 registers whatever is saved, and macOS accepts key 0 with no
    /// modifiers (plain A) but refuses Caps Lock alone.
    static let unregistrableModifiers = HotKey.capsLock

    /// ⌃⌥⌘M, 0.5.0's default start/pause shortcut, which it saved for everyone.
    var isOldDefault: Bool { code == 0x2E && modifiers == HotKey.control | HotKey.option | HotKey.cmd }

    /// A saved shortcut, or nil for none: a recorded one always has ⌘, ⌃ or ⌥.
    static func saved(code: UInt32?, modifiers: UInt32?, label: String?) -> KeyCombo? {
        guard let code, let modifiers, modifiers & (HotKey.cmd | HotKey.option | HotKey.control) != 0 else { return nil }
        let key = String((label ?? "?").drop(while: { "⌃⌥⇧⌘".contains($0) }))
        return KeyCombo(code: code, modifiers: modifiers, label: HotKey.label(modifiers: modifiers, key: key))
    }
}

final class HotKey {
    var onPress: (() -> Void)?
    private var hotKeyRef: EventHotKeyRef?
    private var handler: EventHandlerRef?
    private var registeredKey: (code: UInt32, modifiers: UInt32)?
    fileprivate let eventId = UInt32.random(in: 1...UInt32.max)

    func register(keyCode: UInt32, modifiers: UInt32) throws {
        if let registeredKey, registeredKey.code == keyCode, registeredKey.modifiers == modifiers { return }
        if handler == nil {
            var eventType = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
            let userData = Unmanaged.passUnretained(self).toOpaque()
            let status = InstallEventHandler(GetApplicationEventTarget(), hotKeyCallback, 1, &eventType, userData, &handler)
            guard status == noErr else { throw FBError.message("Couldn't install the shortcut handler (macOS error \(status)).") }
        }
        let id = EventHotKeyID(signature: OSType(0x4D4E544D), id: eventId) // 'MNTM'
        var candidate: EventHotKeyRef?
        let status = RegisterEventHotKey(keyCode, modifiers, id, GetApplicationEventTarget(), OptionBits(kEventHotKeyExclusive), &candidate)
        guard status == noErr else {
            let recovery = registeredKey == nil ? "Choose another shortcut in Settings." : "The previous shortcut has been kept."
            throw FBError.message("Couldn't register that shortcut (macOS error \(status)). It may be in use by another app. \(recovery)")
        }
        if let hotKeyRef { UnregisterEventHotKey(hotKeyRef) }
        hotKeyRef = candidate
        registeredKey = (keyCode, modifiers)
    }

    func unregister() {
        if let hotKeyRef { UnregisterEventHotKey(hotKeyRef) }
        hotKeyRef = nil
        registeredKey = nil
        if let handler { RemoveEventHandler(handler) }
        handler = nil
    }

    deinit { unregister() }

    // Carbon modifier masks.
    static let cmd: UInt32 = 256
    static let shift: UInt32 = 512
    static let capsLock: UInt32 = 1024
    static let option: UInt32 = 2048
    static let control: UInt32 = 4096

    static func carbonModifiers(_ flags: NSEvent.ModifierFlags) -> UInt32 {
        var m: UInt32 = 0
        if flags.contains(.command) { m |= cmd }
        if flags.contains(.shift) { m |= shift }
        if flags.contains(.option) { m |= option }
        if flags.contains(.control) { m |= control }
        return m
    }

    /// The key as printed on the keycap: charactersIgnoringModifiers keeps Shift, which turns ⇧7 into "&".
    /// The layout gives F-keys, arrows, Home/End/Page keys and both Deletes as old control codes (F1 is 0x10), so those
    /// come from charactersIgnoringModifiers, whose function-key values `label` names.
    static func keyName(_ event: NSEvent) -> String {
        guard let plain = event.characters(byApplyingModifiers: []), let scalar = plain.unicodeScalars.first,
              scalar.value >= 0x20, scalar.value != 0x7f else { return event.charactersIgnoringModifiers ?? "?" }
        return plain
    }

    static func label(modifiers: UInt32, key: String) -> String {
        var s = ""
        if modifiers & control != 0 { s += "⌃" }
        if modifiers & option != 0 { s += "⌥" }
        if modifiers & shift != 0 { s += "⇧" }
        if modifiers & cmd != 0 { s += "⌘" }
        let names = ["\u{f700}": "↑", "\u{f701}": "↓", "\u{f702}": "←", "\u{f703}": "→",
                     "\u{f728}": "⌦", "\u{f729}": "↖", "\u{f72b}": "↘", "\u{f72c}": "⇞", "\u{f72d}": "⇟",
                     "\r": "↩", "\u{3}": "⌤", "\t": "⇥", "\u{19}": "⇤", "\u{7f}": "⌫", " ": "Space"]
        if let scalar = key.unicodeScalars.first, key.unicodeScalars.count == 1,
           (0xf704...0xf726).contains(scalar.value) {
            return s + "F\(scalar.value - 0xf704 + 1)"
        }
        return s + (names[key] ?? (key.lowercased() == "space" ? "Space" : key.uppercased()))
    }
}

private func hotKeyCallback(_ next: EventHandlerCallRef?, _ event: EventRef?, _ userData: UnsafeMutableRawPointer?) -> OSStatus {
    guard let userData else { return noErr }
    let hotKey = Unmanaged<HotKey>.fromOpaque(userData).takeUnretainedValue()
    var id = EventHotKeyID()
    guard GetEventParameter(event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
                            nil, MemoryLayout<EventHotKeyID>.size, nil, &id) == noErr,
          id.signature == OSType(0x4D4E544D), id.id == hotKey.eventId else { return OSStatus(eventNotHandledErr) }
    hotKey.onPress?()
    return noErr
}
