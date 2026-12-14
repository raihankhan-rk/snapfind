// SnapFind's few settings, stored in its own preferences domain
// (io.github.raihankhan-rk.snapfind), plus the login item.

import Cocoa
import ServiceManagement

enum Settings {
    private static let store = UserDefaults.standard

    /// Whether SnapFind runs in the background with a menu bar icon and the
    /// global shortcut. Off unless `snapfind finder install` (or the
    /// Homebrew cask) turned it on.
    static var agentEnabled: Bool {
        get { store.bool(forKey: "agentEnabled") }
        set { store.set(newValue, forKey: "agentEnabled") }
    }

    /// The chosen shortcut, or nil for none.
    static var shortcut: Shortcut? {
        get {
            let id = store.string(forKey: "shortcut") ?? Shortcut.default.id
            if id == "none" { return nil }
            return Shortcut.presets.first { $0.id == id } ?? .default
        }
        set { store.set(newValue?.id ?? "none", forKey: "shortcut") }
    }

    static var launchAtLogin: Bool {
        get { store.object(forKey: "launchAtLogin") as? Bool ?? true }
        set { store.set(newValue, forKey: "launchAtLogin") }
    }

    /// Registers or removes SnapFind as a login item, matching the
    /// settings. Shows up in System Settings → General → Login Items.
    static func syncLoginItem() {
        guard #available(macOS 13.0, *) else { return }
        let service = SMAppService.mainApp
        let wanted = agentEnabled && launchAtLogin
        do {
            if wanted, service.status != .enabled {
                try service.register()
            } else if !wanted, service.status == .enabled {
                try service.unregister()
            }
        } catch {
            NSLog("SnapFind: could not update login item: \(error.localizedDescription)")
        }
    }
}
