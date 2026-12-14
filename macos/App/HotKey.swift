// A system-wide keyboard shortcut, using Carbon's RegisterEventHotKey.
//
// This is the API made for exactly this purpose: it needs no Accessibility
// permission and cannot see any other keystrokes. macOS only tells us when
// our one registered combination is pressed.

import Carbon.HIToolbox
import Cocoa

struct Shortcut: Equatable {
    let id: String
    let keyCode: UInt32
    let carbonModifiers: UInt32
    let title: String

    /// The choices offered in the menu bar menu.
    static let presets: [Shortcut] = [
        Shortcut(id: "shift-cmd-space", keyCode: UInt32(kVK_Space),
                 carbonModifiers: UInt32(cmdKey | shiftKey), title: "⇧⌘Space"),
        Shortcut(id: "opt-space", keyCode: UInt32(kVK_Space),
                 carbonModifiers: UInt32(optionKey), title: "⌥Space"),
        Shortcut(id: "ctrl-opt-space", keyCode: UInt32(kVK_Space),
                 carbonModifiers: UInt32(controlKey | optionKey), title: "⌃⌥Space"),
        Shortcut(id: "shift-opt-cmd-f", keyCode: UInt32(kVK_ANSI_F),
                 carbonModifiers: UInt32(cmdKey | optionKey | shiftKey), title: "⇧⌥⌘F"),
    ]

    static let `default` = presets[0]

    /// For showing the shortcut next to a menu item.
    var menuKeyEquivalent: String { keyCode == UInt32(kVK_Space) ? " " : "f" }

    var menuModifiers: NSEvent.ModifierFlags {
        var flags: NSEvent.ModifierFlags = []
        if carbonModifiers & UInt32(cmdKey) != 0 { flags.insert(.command) }
        if carbonModifiers & UInt32(shiftKey) != 0 { flags.insert(.shift) }
        if carbonModifiers & UInt32(optionKey) != 0 { flags.insert(.option) }
        if carbonModifiers & UInt32(controlKey) != 0 { flags.insert(.control) }
        return flags
    }
}

final class HotKey {
    /// Called on the main thread when the shortcut is pressed.
    static var onPress: (() -> Void)?

    private var ref: EventHotKeyRef?
    private static var handlerInstalled = false

    /// Registers `shortcut`, replacing any previous one. Returns false if
    /// macOS refused it (usually because another app already uses it).
    @discardableResult
    func register(_ shortcut: Shortcut) -> Bool {
        unregister()
        HotKey.installHandlerOnce()
        let id = EventHotKeyID(signature: OSType(0x534E_4644), id: 1)  // "SNFD"
        let status = RegisterEventHotKey(
            shortcut.keyCode, shortcut.carbonModifiers, id, GetApplicationEventTarget(), 0, &ref)
        if status != noErr {
            ref = nil
            return false
        }
        return true
    }

    func unregister() {
        if let ref {
            UnregisterEventHotKey(ref)
        }
        ref = nil
    }

    private static func installHandlerOnce() {
        guard !handlerInstalled else { return }
        handlerInstalled = true
        var spec = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(
            GetApplicationEventTarget(),
            { _, _, _ in
                DispatchQueue.main.async { HotKey.onPress?() }
                return noErr
            }, 1, &spec, nil, nil)
    }
}
