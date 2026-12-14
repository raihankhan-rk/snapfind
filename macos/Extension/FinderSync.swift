// SnapFind Finder extension.
//
// Uses Apple's FinderSync API (the same one Dropbox and Google Drive use) to
// add a SnapFind button to Finder's toolbar and a "Search Here with SnapFind"
// item to Finder's right-click menus. It does nothing else: no badges, no
// file access, no network. When clicked it opens the SnapFind search panel
// through the snapfind:// URL, passing the folder you are looking at.
//
// The extension runs inside Apple's app sandbox, which Finder requires.

import Cocoa
import FinderSync

@objc(FinderSync)
final class FinderSync: FIFinderSync {
    override init() {
        super.init()
        // Offer the button and menu items in every folder.
        FIFinderSyncController.default().directoryURLs = [URL(fileURLWithPath: "/")]
    }

    // MARK: Toolbar button

    override var toolbarItemName: String { "SnapFind" }

    override var toolbarItemToolTip: String { "Search with SnapFind" }

    override var toolbarItemImage: NSImage {
        let image = NSImage(systemSymbolName: "magnifyingglass.circle", accessibilityDescription: "SnapFind")
            ?? NSImage(named: NSImage.revealFreestandingTemplateName)!
        image.isTemplate = true
        return image
    }

    // MARK: Menus

    override func menu(for menuKind: FIMenuKind) -> NSMenu {
        let menu = NSMenu(title: "")
        let here = NSMenuItem(title: "Search Here with SnapFind", action: #selector(searchHere(_:)), keyEquivalent: "")
        here.image = NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil)
        menu.addItem(here)

        if menuKind == .toolbarItemMenu {
            let everywhere = NSMenuItem(
                title: "Search This Mac with SnapFind", action: #selector(searchEverywhere(_:)), keyEquivalent: "")
            everywhere.image = NSImage(systemSymbolName: "desktopcomputer", accessibilityDescription: nil)
            menu.addItem(everywhere)
        }
        return menu
    }

    @objc func searchHere(_ sender: AnyObject?) {
        let controller = FIFinderSyncController.default()
        var items = [URLQueryItem]()
        if let dir = controller.targetedURL() {
            items.append(URLQueryItem(name: "dir", value: dir.path))
        }
        // Right-clicking a single folder searches inside that folder; the app
        // checks that it really is a folder (this sandboxed extension cannot).
        if let selected = controller.selectedItemURLs(), selected.count == 1 {
            items.append(URLQueryItem(name: "selected", value: selected[0].path))
        }
        open(items)
    }

    @objc func searchEverywhere(_ sender: AnyObject?) {
        open([URLQueryItem(name: "scope", value: "mac")])
    }

    private func open(_ items: [URLQueryItem]) {
        var components = URLComponents()
        components.scheme = "snapfind"
        components.host = "search"
        components.queryItems = items
        if let url = components.url {
            NSWorkspace.shared.open(url)
        }
    }
}
