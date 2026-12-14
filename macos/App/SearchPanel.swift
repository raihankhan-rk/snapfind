// The SnapFind search panel: a Spotlight-style floating bar that grows to
// show ranked results as you type.
//
// Keys: ↑↓ move · ↩ show in Finder (folders open) · ⌘↩ open · ⌘Y Quick Look
//       ⇥ switch folder / This Mac · ⌘⇧C copy path · esc clear, then close

import Cocoa
import Quartz

final class SearchPanel: NSPanel, NSWindowDelegate, NSTextFieldDelegate, NSTableViewDataSource,
    NSTableViewDelegate, QLPreviewPanelDataSource, QLPreviewPanelDelegate
{
    private enum Layout {
        static let width: CGFloat = 720
        static let bar: CGFloat = 62
        static let row: CGFloat = 52
        static let maxRows = 8
        static let footer: CGFloat = 34
        static let message: CGFloat = 150
        static let radius: CGFloat = 16
    }

    private enum State {
        case idle, searching, results, empty, failed(String)
    }

    private let engine: Engine
    private var folder: URL?
    private var results: [URL] = []
    private var terms: [String] = []
    private var state = State.idle
    private var debounce: DispatchWorkItem?
    private var spinnerDelay: DispatchWorkItem?
    private var lastDuration = 0

    private let field = NSTextField()
    private let icon = NSImageView()
    private let spinner = NSProgressIndicator()
    private let scope = NSSegmentedControl()
    private let separator = NSBox()
    private let scroll = NSScrollView()
    private let table = NSTableView()
    private let message = MessageView()
    private let status = NSTextField(labelWithString: "")
    private let hints = NSTextField(labelWithString: "")

    /// Called after the panel closes.
    var onClose: (() -> Void)?

    init(engine: Engine) {
        self.engine = engine
        super.init(
            contentRect: NSRect(x: 0, y: 0, width: Layout.width, height: Layout.bar + Layout.footer),
            styleMask: [.borderless, .fullSizeContentView], backing: .buffered, defer: false)
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        level = .floating
        isMovableByWindowBackground = true
        hidesOnDeactivate = false
        isReleasedWhenClosed = false
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
        delegate = self
        buildUI()
    }

    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }

    // MARK: Showing

    /// Shows the panel searching `folder` (or This Mac if nil), optionally
    /// starting with `query` in the search field.
    func show(folder: URL?, query: String? = nil) {
        self.folder = folder
        scope.selectedSegment = folder == nil ? 1 : 0
        updateScopeLabels()
        if let query { field.stringValue = query }

        positionOnActiveScreen()
        NSApp.activate(ignoringOtherApps: true)
        makeKeyAndOrderFront(nil)
        makeFirstResponder(field)
        field.currentEditor()?.selectAll(nil)
        runSearch()
    }

    private func positionOnActiveScreen() {
        let mouse = NSEvent.mouseLocation
        let screen = NSScreen.screens.first { $0.frame.contains(mouse) } ?? NSScreen.main
        guard let visible = screen?.visibleFrame else {
            center()
            return
        }
        let top = visible.maxY - visible.height * 0.2
        setFrameTopLeftPoint(NSPoint(x: visible.midX - Layout.width / 2, y: top))
    }

    private var activeFolder: URL? { scope.selectedSegment == 0 ? folder : nil }

    private func updateScopeLabels() {
        if let folder {
            var name = FileManager.default.displayName(atPath: folder.path)
            if name.count > 22 { name = String(name.prefix(21)) + "…" }
            scope.setLabel(name, forSegment: 0)
            scope.setEnabled(true, forSegment: 0)
        } else {
            scope.setLabel("This Folder", forSegment: 0)
            scope.setEnabled(false, forSegment: 0)
        }
        scope.setLabel("This Mac", forSegment: 1)
        scope.sizeToFit()
    }

    // MARK: Layout

    private func buildUI() {
        let root = NSVisualEffectView()
        root.material = .popover
        root.blendingMode = .behindWindow
        root.state = .active
        root.maskImage = Self.roundedMask(radius: Layout.radius)
        contentView = root

        icon.image = NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil)
        icon.symbolConfiguration = .init(pointSize: 19, weight: .regular)
        icon.contentTintColor = .secondaryLabelColor

        field.isBordered = false
        field.drawsBackground = false
        field.focusRingType = .none
        field.font = .systemFont(ofSize: 22, weight: .regular)
        field.placeholderString = "Search file names"
        field.cell?.isScrollable = true
        field.cell?.usesSingleLineMode = true
        field.delegate = self

        spinner.style = .spinning
        spinner.controlSize = .small
        spinner.isDisplayedWhenStopped = false

        scope.segmentCount = 2
        scope.trackingMode = .selectOne
        scope.controlSize = .regular
        scope.setImage(NSImage(systemSymbolName: "folder", accessibilityDescription: nil), forSegment: 0)
        scope.setImage(NSImage(systemSymbolName: "laptopcomputer", accessibilityDescription: nil), forSegment: 1)
        scope.setImageScaling(.scaleProportionallyDown, forSegment: 0)
        scope.setImageScaling(.scaleProportionallyDown, forSegment: 1)
        scope.target = self
        scope.action = #selector(scopeChanged)
        scope.toolTip = "Press ⇥ to switch"

        separator.boxType = .separator

        let column = NSTableColumn(identifier: .init("result"))
        table.addTableColumn(column)
        table.headerView = nil
        table.rowHeight = Layout.row
        table.intercellSpacing = NSSize(width: 0, height: 0)
        table.backgroundColor = .clear
        table.style = .plain
        table.selectionHighlightStyle = .regular
        table.focusRingType = .none
        table.dataSource = self
        table.delegate = self
        table.target = self
        table.doubleAction = #selector(primaryAction)
        table.refusesFirstResponder = true
        table.setDraggingSourceOperationMask(.copy, forLocal: false)

        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.drawsBackground = false
        scroll.contentInsets = NSEdgeInsets(top: 4, left: 0, bottom: 4, right: 0)

        status.font = .systemFont(ofSize: 11)
        status.textColor = .secondaryLabelColor
        status.lineBreakMode = .byTruncatingTail
        hints.attributedStringValue = Self.hintText()
        hints.alignment = .right

        message.onAction = { [weak self] in self?.messageAction() }

        for v in [icon, field, spinner, scope, separator, scroll, message, status, hints] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            root.addSubview(v)
        }
        status.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)

        NSLayoutConstraint.activate([
            icon.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 20),
            icon.centerYAnchor.constraint(equalTo: root.topAnchor, constant: Layout.bar / 2),
            field.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: 12),
            field.centerYAnchor.constraint(equalTo: icon.centerYAnchor),
            spinner.leadingAnchor.constraint(equalTo: field.trailingAnchor, constant: 8),
            spinner.centerYAnchor.constraint(equalTo: icon.centerYAnchor),
            scope.leadingAnchor.constraint(equalTo: spinner.trailingAnchor, constant: 10),
            scope.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -16),
            scope.centerYAnchor.constraint(equalTo: icon.centerYAnchor),

            separator.topAnchor.constraint(equalTo: root.topAnchor, constant: Layout.bar),
            separator.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            separator.trailingAnchor.constraint(equalTo: root.trailingAnchor),

            scroll.topAnchor.constraint(equalTo: separator.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 6),
            scroll.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -6),
            scroll.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -Layout.footer),

            message.topAnchor.constraint(equalTo: separator.bottomAnchor),
            message.leadingAnchor.constraint(equalTo: root.leadingAnchor),
            message.trailingAnchor.constraint(equalTo: root.trailingAnchor),
            message.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -Layout.footer),

            status.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 20),
            status.centerYAnchor.constraint(equalTo: root.bottomAnchor, constant: -Layout.footer / 2),
            hints.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -18),
            hints.centerYAnchor.constraint(equalTo: status.centerYAnchor),
            status.trailingAnchor.constraint(lessThanOrEqualTo: hints.leadingAnchor, constant: -12),
        ])
        render()
    }

    /// A stretchable rounded-rectangle mask, so the window (and its shadow)
    /// has rounded corners.
    private static func roundedMask(radius: CGFloat) -> NSImage {
        let edge = 2 * radius + 1
        let image = NSImage(size: NSSize(width: edge, height: edge), flipped: false) { rect in
            NSColor.black.setFill()
            NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius).fill()
            return true
        }
        image.capInsets = NSEdgeInsets(top: radius, left: radius, bottom: radius, right: radius)
        image.resizingMode = .stretch
        return image
    }

    private static func hintText() -> NSAttributedString {
        let out = NSMutableAttributedString()
        let pairs = [("↩", "Show"), ("⌘↩", "Open"), ("⌘Y", "Preview"), ("⇥", "Scope"), ("esc", "Close")]
        for (i, (key, label)) in pairs.enumerated() {
            if i > 0 { out.append(NSAttributedString(string: "    ")) }
            out.append(NSAttributedString(string: key, attributes: [
                .font: NSFont.systemFont(ofSize: 11, weight: .semibold),
                .foregroundColor: NSColor.secondaryLabelColor,
            ]))
            out.append(NSAttributedString(string: " " + label, attributes: [
                .font: NSFont.systemFont(ofSize: 11),
                .foregroundColor: NSColor.tertiaryLabelColor,
            ]))
        }
        return out
    }

    // MARK: State and size

    /// Updates visibility, texts and the window height for the current state.
    private func render() {
        var body: CGFloat = 0
        scroll.isHidden = true
        message.isHidden = true

        let place = activeFolder.map { "“\(FileManager.default.displayName(atPath: $0.path))”" } ?? "This Mac"
        switch state {
        case .idle:
            status.stringValue = "Searching \(place)"
        case .searching:
            if !results.isEmpty {
                scroll.isHidden = false
                body = listHeight
            }
            status.stringValue = "Searching \(place)…"
        case .results:
            scroll.isHidden = false
            body = listHeight
            let count = results.count >= Engine.limit ? "\(Engine.limit)+" : "\(results.count)"
            status.stringValue = "\(count) result\(results.count == 1 ? "" : "s") in \(place) · \(lastDuration) ms"
        case .empty:
            message.isHidden = false
            body = Layout.message
            let query = field.stringValue.trimmingCharacters(in: .whitespaces)
            let alternative = activeFolder != nil ? "Press ⇥ to search This Mac." : "Check the spelling, or try fewer words."
            message.show(
                symbol: "magnifyingglass", title: "No file names contain “\(query)”",
                detail: "in \(place). \(alternative)", action: nil)
            status.stringValue = "No results"
        case .failed(let reason):
            message.isHidden = false
            body = Layout.message
            let permission = reason.localizedCaseInsensitiveContains("permission")
            message.show(
                symbol: permission ? "lock" : "exclamationmark.triangle",
                title: permission ? "SnapFind needs access to this folder" : "Search failed",
                detail: permission
                    ? "Allow SnapFind under Privacy & Security → Files & Folders, then search again."
                    : reason,
                action: permission ? "Open Privacy Settings" : nil)
            status.stringValue = permission ? "No access" : "Error"
        }
        separator.isHidden = body == 0

        let height = Layout.bar + (body > 0 ? body + 1 : 0) + Layout.footer
        var frame = self.frame
        if abs(frame.height - height) > 0.5 {
            let top = frame.maxY
            frame.size.height = height
            frame.origin.y = top - height
            setFrame(frame, display: true)
        }
    }

    private var listHeight: CGFloat {
        CGFloat(min(max(results.count, 1), Layout.maxRows)) * Layout.row + 8
    }

    // MARK: Searching

    @objc private func scopeChanged() {
        render()
        runSearch()
    }

    private func toggleScope() {
        guard folder != nil else { return }
        scope.selectedSegment = scope.selectedSegment == 0 ? 1 : 0
        scopeChanged()
    }

    func controlTextDidChange(_ obj: Notification) {
        // A short pause between keystrokes avoids a search per key.
        debounce?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.runSearch() }
        debounce = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.07, execute: work)
    }

    private func runSearch() {
        let text = field.stringValue
        terms = text.split(whereSeparator: \.isWhitespace).map(String.init)
        guard !terms.isEmpty else {
            engine.cancel()
            results = []
            table.reloadData()
            stopSpinner()
            state = .idle
            render()
            return
        }

        // Only show the spinner if the search is noticeably slow.
        spinnerDelay?.cancel()
        let delay = DispatchWorkItem { [weak self] in
            self?.spinner.startAnimation(nil)
            if case .results = self?.state { return }
            self?.state = .searching
            self?.render()
        }
        spinnerDelay = delay
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15, execute: delay)

        let started = Date()
        engine.search(text, in: activeFolder) { [weak self] urls, failure in
            guard let self else { return }
            self.stopSpinner()
            self.lastDuration = Int(Date().timeIntervalSince(started) * 1000)
            self.results = urls
            self.table.reloadData()
            if let failure {
                self.state = .failed(failure)
            } else if urls.isEmpty {
                self.state = .empty
            } else {
                self.state = .results
                self.table.selectRowIndexes([0], byExtendingSelection: false)
                self.table.scrollRowToVisible(0)
            }
            self.render()
            self.refreshQuickLook()
        }
    }

    private func stopSpinner() {
        spinnerDelay?.cancel()
        spinner.stopAnimation(nil)
    }

    private func messageAction() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders") {
            NSWorkspace.shared.open(url)
        }
    }

    // MARK: Keyboard

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(NSResponder.moveDown(_:)):
            moveSelection(by: 1)
        case #selector(NSResponder.moveUp(_:)):
            moveSelection(by: -1)
        case #selector(NSResponder.insertTab(_:)), #selector(NSResponder.insertBacktab(_:)):
            toggleScope()
        case #selector(NSResponder.insertNewline(_:)):
            if NSEvent.modifierFlags.contains(.command) { secondaryAction() } else { primaryAction() }
        case #selector(NSResponder.cancelOperation(_:)):
            escape()
        default:
            return false
        }
        return true
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        let key = event.charactersIgnoringModifiers?.lowercased()
        switch (flags, key) {
        case (.command, "y"):
            toggleQuickLook()
        case ([.command, .shift], "c"):
            copyPath()
        case (.command, "f"):
            engine.showAllInFinder(field.stringValue, in: activeFolder)
            close()
        case (.command, "w"):
            close()
        case (.control, "n"):
            moveSelection(by: 1)
        case (.control, "p"):
            moveSelection(by: -1)
        default:
            return super.performKeyEquivalent(with: event)
        }
        return true
    }

    override func cancelOperation(_ sender: Any?) { escape() }

    /// Esc clears the search first, then closes.
    private func escape() {
        if field.stringValue.isEmpty {
            close()
        } else {
            field.stringValue = ""
            runSearch()
        }
    }

    private func moveSelection(by delta: Int) {
        guard !results.isEmpty else { return }
        let row = max(0, min(results.count - 1, table.selectedRow + delta))
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.scrollRowToVisible(row)
        refreshQuickLook()
    }

    private var selected: URL? {
        let row = table.selectedRow
        return results.indices.contains(row) ? results[row] : nil
    }

    private func isFolder(_ url: URL) -> Bool {
        let values = try? url.resourceValues(forKeys: [.isDirectoryKey, .isPackageKey])
        return values?.isDirectory == true && values?.isPackage != true
    }

    /// ↩: open folders in Finder, show files selected in their folder.
    @objc private func primaryAction() {
        guard let url = selected else { return }
        close()
        if isFolder(url) {
            NSWorkspace.shared.open(url)
        } else {
            NSWorkspace.shared.activateFileViewerSelecting([url])
        }
    }

    /// ⌘↩: open files with their app, show folders selected in their parent.
    private func secondaryAction() {
        guard let url = selected else { return }
        close()
        if isFolder(url) {
            NSWorkspace.shared.activateFileViewerSelecting([url])
        } else {
            NSWorkspace.shared.open(url)
        }
    }

    private func copyPath() {
        guard let url = selected else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(url.path, forType: .string)
        status.stringValue = "Copied path"
    }

    // MARK: Closing

    func windowDidResignKey(_ notification: Notification) {
        // Like Spotlight: clicking elsewhere closes the panel, except when
        // focus moved to our own Quick Look preview.
        if QLPreviewPanel.sharedPreviewPanelExists(), QLPreviewPanel.shared().isVisible { return }
        if isVisible { close() }
    }

    override func close() {
        debounce?.cancel()
        engine.cancel()
        stopSpinner()
        if QLPreviewPanel.sharedPreviewPanelExists(), QLPreviewPanel.shared().isVisible {
            QLPreviewPanel.shared().orderOut(nil)
        }
        let wasVisible = isVisible
        super.close()
        if wasVisible { onClose?() }
    }

    // MARK: Quick Look

    private func toggleQuickLook() {
        guard selected != nil else { return }
        let ql = QLPreviewPanel.shared()!
        if QLPreviewPanel.sharedPreviewPanelExists(), ql.isVisible {
            ql.orderOut(nil)
            makeKey()
        } else {
            ql.makeKeyAndOrderFront(nil)
        }
    }

    private func refreshQuickLook() {
        if QLPreviewPanel.sharedPreviewPanelExists(), QLPreviewPanel.shared().isVisible {
            QLPreviewPanel.shared().reloadData()
        }
    }

    override func acceptsPreviewPanelControl(_ panel: QLPreviewPanel!) -> Bool { true }

    override func beginPreviewPanelControl(_ panel: QLPreviewPanel!) {
        panel.dataSource = self
        panel.delegate = self
    }

    override func endPreviewPanelControl(_ panel: QLPreviewPanel!) {
        panel.dataSource = nil
        panel.delegate = nil
    }

    func numberOfPreviewItems(in panel: QLPreviewPanel!) -> Int { selected == nil ? 0 : 1 }

    func previewPanel(_ panel: QLPreviewPanel!, previewItemAt index: Int) -> QLPreviewItem! {
        selected as NSURL?
    }

    /// Arrow keys keep moving through results while the preview has focus.
    func previewPanel(_ panel: QLPreviewPanel!, handle event: NSEvent!) -> Bool {
        guard event.type == .keyDown else { return false }
        switch Int(event.keyCode) {
        case 125: moveSelection(by: 1)  // down
        case 126: moveSelection(by: -1)  // up
        default: return false
        }
        return true
    }

    // MARK: Table

    func numberOfRows(in tableView: NSTableView) -> Int { results.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let id = NSUserInterfaceItemIdentifier("ResultCell")
        let cell = (tableView.makeView(withIdentifier: id, owner: nil) as? ResultCell) ?? ResultCell(identifier: id)
        cell.show(results[row], terms: terms)
        return cell
    }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        ResultRowView()
    }

    func tableViewSelectionDidChange(_ notification: Notification) { refreshQuickLook() }

    /// Drag a result out to the Desktop, Mail, a Finder window…
    func tableView(_ tableView: NSTableView, pasteboardWriterForRow row: Int) -> NSPasteboardWriting? {
        results[row] as NSURL
    }
}

// MARK: - Rows

/// Rounded, accent-colored selection, always drawn as active.
private final class ResultRowView: NSTableRowView {
    override var isEmphasized: Bool {
        get { true }
        set {}
    }

    override func drawSelection(in dirtyRect: NSRect) {
        let rect = bounds.insetBy(dx: 4, dy: 2)
        NSColor.controlAccentColor.withAlphaComponent(0.9).setFill()
        NSBezierPath(roundedRect: rect, xRadius: 8, yRadius: 8).fill()
    }
}

/// One result: icon, name with the matching parts in bold, its folder, and
/// when it was last changed.
private final class ResultCell: NSTableCellView {
    private let iconView = NSImageView()
    private let name = NSTextField(labelWithString: "")
    private let path = NSTextField(labelWithString: "")
    private let date = NSTextField(labelWithString: "")
    private var url: URL?
    private var terms: [String] = []

    init(identifier: NSUserInterfaceItemIdentifier) {
        super.init(frame: .zero)
        self.identifier = identifier
        name.lineBreakMode = .byTruncatingMiddle
        path.font = .systemFont(ofSize: 11.5)
        path.lineBreakMode = .byTruncatingHead
        date.font = .monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        date.alignment = .right
        date.setContentCompressionResistancePriority(.required, for: .horizontal)
        date.setContentHuggingPriority(.required, for: .horizontal)
        for v in [iconView, name, path, date] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            addSubview(v)
        }
        NSLayoutConstraint.activate([
            iconView.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14),
            iconView.centerYAnchor.constraint(equalTo: centerYAnchor),
            iconView.widthAnchor.constraint(equalToConstant: 32),
            iconView.heightAnchor.constraint(equalToConstant: 32),
            name.leadingAnchor.constraint(equalTo: iconView.trailingAnchor, constant: 12),
            name.bottomAnchor.constraint(equalTo: centerYAnchor, constant: 1),
            name.trailingAnchor.constraint(lessThanOrEqualTo: date.leadingAnchor, constant: -12),
            path.leadingAnchor.constraint(equalTo: name.leadingAnchor),
            path.topAnchor.constraint(equalTo: centerYAnchor, constant: 2),
            path.trailingAnchor.constraint(lessThanOrEqualTo: date.leadingAnchor, constant: -12),
            date.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -16),
            date.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) { nil }

    override var backgroundStyle: NSView.BackgroundStyle {
        didSet { applyText() }
    }

    func show(_ url: URL, terms: [String]) {
        self.url = url
        self.terms = terms
        iconView.image = NSWorkspace.shared.icon(forFile: url.path)
        let modified = (try? url.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate
        date.stringValue = modified.map(Self.relative) ?? ""
        applyText()
    }

    private func applyText() {
        guard let url else { return }
        let selected = backgroundStyle == .emphasized
        let primary: NSColor = selected ? .white : .labelColor
        let secondary: NSColor = selected ? .white.withAlphaComponent(0.8) : .secondaryLabelColor

        // Name, with every search word highlighted.
        let display = FileManager.default.displayName(atPath: url.path)
        // Non-matching letters slightly dimmer, so the bold matches stand out.
        let rest = terms.isEmpty ? primary : primary.withAlphaComponent(selected ? 0.85 : 0.75)
        let attributed = NSMutableAttributedString(string: display, attributes: [
            .font: NSFont.systemFont(ofSize: 13.5),
            .foregroundColor: rest,
        ])
        let ns = display as NSString
        for term in terms {
            var searchRange = NSRange(location: 0, length: ns.length)
            while searchRange.length > 0 {
                let found = ns.range(of: term, options: [.caseInsensitive, .diacriticInsensitive], range: searchRange)
                if found.location == NSNotFound { break }
                attributed.addAttributes(
                    [.font: NSFont.systemFont(ofSize: 13.5, weight: .bold), .foregroundColor: primary], range: found)
                let next = found.location + max(found.length, 1)
                searchRange = NSRange(location: next, length: ns.length - next)
            }
        }
        name.attributedStringValue = attributed

        let parent = url.deletingLastPathComponent().path
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        path.stringValue = parent.hasPrefix(home) ? "~" + parent.dropFirst(home.count) : parent
        path.textColor = secondary
        date.textColor = selected ? .white.withAlphaComponent(0.75) : .tertiaryLabelColor
    }

    private static let timeFormat: DateFormatter = {
        let f = DateFormatter()
        f.timeStyle = .short
        f.dateStyle = .none
        return f
    }()

    private static let shortDate: DateFormatter = {
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate("d MMM")
        return f
    }()

    private static let longDate: DateFormatter = {
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate("MMM yyyy")
        return f
    }()

    private static let weekday: DateFormatter = {
        let f = DateFormatter()
        f.setLocalizedDateFormatFromTemplate("EEEE")
        return f
    }()

    /// "14:32", "Yesterday", "Tuesday", "12 Mar", "Mar 2024".
    static func relative(_ date: Date) -> String {
        let calendar = Calendar.current
        if calendar.isDateInToday(date) { return timeFormat.string(from: date) }
        if calendar.isDateInYesterday(date) { return "Yesterday" }
        let days = calendar.dateComponents([.day], from: date, to: Date()).day ?? 0
        if days < 7 { return weekday.string(from: date) }
        if calendar.isDate(date, equalTo: Date(), toGranularity: .year) { return shortDate.string(from: date) }
        return longDate.string(from: date)
    }
}

// MARK: - Empty and error states

private final class MessageView: NSView {
    private let symbol = NSImageView()
    private let title = NSTextField(labelWithString: "")
    private let detail = NSTextField(wrappingLabelWithString: "")
    private let button = NSButton(title: "", target: nil, action: nil)
    var onAction: (() -> Void)?

    override init(frame: NSRect) {
        super.init(frame: frame)
        symbol.symbolConfiguration = .init(pointSize: 26, weight: .light)
        symbol.contentTintColor = .tertiaryLabelColor
        title.font = .systemFont(ofSize: 14, weight: .semibold)
        title.alignment = .center
        title.lineBreakMode = .byTruncatingMiddle
        detail.font = .systemFont(ofSize: 12)
        detail.textColor = .secondaryLabelColor
        detail.alignment = .center
        button.bezelStyle = .rounded
        button.target = self
        button.action = #selector(tapped)

        let stack = NSStackView(views: [symbol, title, detail, button])
        stack.orientation = .vertical
        stack.spacing = 6
        stack.setCustomSpacing(10, after: symbol)
        stack.setCustomSpacing(12, after: detail)
        stack.translatesAutoresizingMaskIntoConstraints = false
        addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: centerYAnchor),
            stack.widthAnchor.constraint(lessThanOrEqualTo: widthAnchor, constant: -80),
            title.widthAnchor.constraint(lessThanOrEqualTo: stack.widthAnchor),
            detail.widthAnchor.constraint(lessThanOrEqualTo: stack.widthAnchor),
        ])
    }

    required init?(coder: NSCoder) { nil }

    func show(symbol name: String, title: String, detail: String, action: String?) {
        symbol.image = NSImage(systemSymbolName: name, accessibilityDescription: nil)
        self.title.stringValue = title
        self.detail.stringValue = detail
        button.title = action ?? ""
        button.isHidden = action == nil
    }

    @objc private func tapped() { onAction?() }
}
