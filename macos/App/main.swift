// SnapFind.app: the search panel for Finder.
//
// Two ways to run:
//
// - On demand (default): Finder's SnapFind button or right-click item opens
//   a snapfind://search link, the panel appears, and the app quits when the
//   panel closes.
// - Background (turned on by `snapfind finder install` or the Homebrew
//   cask): a menu bar icon and a global shortcut (⇧⌘Space by default) that
//   searches the folder in the front Finder window. It starts at login and
//   is always visible in the menu bar, where it can be changed or quit.
//
// Command-line switches used by the `snapfind` CLI (no UI):
//   --enable-agent    turn background mode on and register the login item
//   --disable-agent   turn it off and remove the login item
//   --background      start in background mode without showing the panel

import Cocoa

// Handle the CLI switches before any UI starts.
let arguments = CommandLine.arguments
if arguments.contains("--enable-agent") || arguments.contains("--disable-agent") {
    Settings.agentEnabled = arguments.contains("--enable-agent")
    Settings.syncLoginItem()
    UserDefaults.standard.synchronize()
    exit(0)
}

final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private var panel: SearchPanel?
    private var statusItem: NSStatusItem?
    private let hotKey = HotKey()
    private var hotKeyFailed = false
    private var receivedURL = false

    func applicationWillFinishLaunching(_ notification: Notification) {
        NSAppleEventManager.shared().setEventHandler(
            self, andSelector: #selector(handleURL(_:reply:)),
            forEventClass: AEEventClass(kInternetEventClass), andEventID: AEEventID(kAEGetURL))
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard let engine = Engine() else {
            let alert = NSAlert()
            alert.messageText = "SnapFind is damaged"
            alert.informativeText = "The snapfind search engine is missing from the app. Please reinstall SnapFind."
            alert.runModal()
            NSApp.terminate(nil)
            return
        }
        let panel = SearchPanel(engine: engine)
        panel.onClose = { [weak self] in self?.panelDidClose() }
        self.panel = panel

        Settings.syncLoginItem()
        if Settings.agentEnabled {
            startAgent()
        }

        let background = arguments.contains("--background")
        DispatchQueue.main.async {
            if self.receivedURL { return }
            if Settings.agentEnabled {
                // Started at login or by the CLI: the menu bar icon is all we
                // show. The shortcut or the menu opens the panel.
                return
            }
            if background {
                NSApp.terminate(nil)
                return
            }
            // Opened directly (Launchpad, Finder double-click): search This Mac.
            self.showPanel(folder: nil)
        }
    }

    // MARK: Showing the panel

    private func showPanel(folder: URL?, query: String? = nil) {
        panel?.show(folder: folder, query: query)
    }

    private func panelDidClose() {
        if Settings.agentEnabled {
            // Give focus back to whatever was in front before.
            if NSApp.isActive { NSApp.hide(nil) }
        } else {
            NSApp.terminate(nil)
        }
    }

    /// Clicking SnapFind in Launchpad or the Dock while it is running.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        showPanel(folder: nil)
        return false
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    // MARK: snapfind:// links

    @objc private func handleURL(_ event: NSAppleEventDescriptor, reply: NSAppleEventDescriptor) {
        receivedURL = true
        guard
            let string = event.paramDescriptor(forKeyword: keyDirectObject)?.stringValue,
            let components = URLComponents(string: string),
            components.scheme == "snapfind", components.host == "search"
        else { return }

        let items = components.queryItems ?? []
        let folder = Self.folder(from: items)
        // An optional starting text. It only fills the search field.
        let query = items.first { $0.name == "q" }?.value.map { String($0.prefix(200)) }
        DispatchQueue.main.async { self.showPanel(folder: folder, query: query) }
    }

    /// Picks the folder to search from the URL. Any app or web page can open
    /// a snapfind:// URL, so its values are only used if they name a real,
    /// absolute folder; all that can happen is the panel opening there.
    static func folder(from items: [URLQueryItem]) -> URL? {
        let values = Dictionary(items.map { ($0.name, $0.value ?? "") }, uniquingKeysWith: { a, _ in a })
        if values["scope"] == "mac" { return nil }
        for key in ["selected", "dir"] {
            if let path = values[key], let dir = existingFolder(path) { return dir }
        }
        return nil
    }

    static func existingFolder(_ path: String) -> URL? {
        guard path.hasPrefix("/") else { return nil }
        let url = URL(fileURLWithPath: path).standardizedFileURL
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir), isDir.boolValue else {
            return nil
        }
        // Packages such as apps look like files in Finder; don't search inside.
        if NSWorkspace.shared.isFilePackage(atPath: url.path) { return nil }
        return url
    }

    // MARK: Background mode

    private func startAgent() {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        if let button = item.button {
            let image = NSImage(systemSymbolName: "magnifyingglass.circle", accessibilityDescription: "SnapFind")
            image?.isTemplate = true
            button.image = image
        }
        let menu = NSMenu()
        menu.delegate = self
        item.menu = menu
        statusItem = item

        HotKey.onPress = { [weak self] in self?.hotKeyPressed() }
        applyShortcut()
    }

    private func applyShortcut() {
        if let shortcut = Settings.shortcut {
            hotKeyFailed = !hotKey.register(shortcut)
        } else {
            hotKey.unregister()
            hotKeyFailed = false
        }
    }

    private func hotKeyPressed() {
        guard let panel else { return }
        if panel.isVisible && panel.isKeyWindow {
            panel.close()
            return
        }
        // Ask Finder before we take focus away from it.
        showPanel(folder: FinderContext.frontFolder())
    }

    // Rebuilt every time it opens, so it always shows current settings.
    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()

        let search = menu.addItem(withTitle: "Search…", action: #selector(menuSearch), keyEquivalent: "")
        search.target = self
        if let shortcut = Settings.shortcut, !hotKeyFailed {
            search.keyEquivalent = shortcut.menuKeyEquivalent
            search.keyEquivalentModifierMask = shortcut.menuModifiers
        }
        if hotKeyFailed, let shortcut = Settings.shortcut {
            let warn = menu.addItem(
                withTitle: "\(shortcut.title) is used by another app. Pick another below.", action: nil,
                keyEquivalent: "")
            warn.isEnabled = false
        }
        menu.addItem(.separator())

        let shortcutItem = menu.addItem(withTitle: "Keyboard Shortcut", action: nil, keyEquivalent: "")
        let sub = NSMenu()
        for preset in Shortcut.presets {
            let item = sub.addItem(withTitle: preset.title, action: #selector(pickShortcut(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = preset.id
            item.state = Settings.shortcut == preset ? .on : .off
        }
        sub.addItem(.separator())
        let none = sub.addItem(withTitle: "None", action: #selector(pickShortcut(_:)), keyEquivalent: "")
        none.target = self
        none.representedObject = "none"
        none.state = Settings.shortcut == nil ? .on : .off
        shortcutItem.submenu = sub

        if #available(macOS 13.0, *) {
            let login = menu.addItem(
                withTitle: "Open at Login", action: #selector(toggleLogin), keyEquivalent: "")
            login.target = self
            login.state = Settings.launchAtLogin ? .on : .off
        }

        menu.addItem(.separator())
        let about = menu.addItem(withTitle: "About SnapFind", action: #selector(about), keyEquivalent: "")
        about.target = self
        let quit = menu.addItem(withTitle: "Quit SnapFind", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        quit.target = NSApp
    }

    @objc private func menuSearch() { showPanel(folder: nil) }

    @objc private func pickShortcut(_ sender: NSMenuItem) {
        let id = sender.representedObject as? String
        Settings.shortcut = Shortcut.presets.first { $0.id == id }
        applyShortcut()
    }

    @objc private func toggleLogin() {
        Settings.launchAtLogin.toggle()
        Settings.syncLoginItem()
    }

    @objc private func about() {
        NSApp.activate(ignoringOtherApps: true)
        NSApp.orderFrontStandardAboutPanel(options: [
            .credits: NSAttributedString(
                string: "Fast, smarter file search for Finder.\nNo network access, no telemetry.\nMIT OR Apache-2.0",
                attributes: [.font: NSFont.systemFont(ofSize: 11), .foregroundColor: NSColor.secondaryLabelColor])
        ])
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
