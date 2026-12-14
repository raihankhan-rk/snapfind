// Asks Finder which folder its front window is showing, so the global
// shortcut can search "here".
//
// This uses one read-only Apple Event to Finder. The first time, macOS asks
// whether SnapFind may control Finder; if you decline, the shortcut simply
// searches This Mac instead.

import Cocoa

enum FinderContext {
    static let finderBundleID = "com.apple.finder"

    private static let script = NSAppleScript(source: """
        tell application id "com.apple.finder"
            if (count of Finder windows) is 0 then return ""
            try
                return POSIX path of (target of front Finder window as alias)
            on error
                return ""
            end try
        end tell
        """)

    /// The folder in the front Finder window, if Finder is the active app.
    static func frontFolder() -> URL? {
        guard NSWorkspace.shared.frontmostApplication?.bundleIdentifier == finderBundleID else {
            return nil
        }
        var error: NSDictionary?
        guard let path = script?.executeAndReturnError(&error).stringValue,
            path.hasPrefix("/")
        else { return nil }
        return URL(fileURLWithPath: path, isDirectory: true)
    }
}
