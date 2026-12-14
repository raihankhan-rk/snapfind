// Runs the bundled `snapfind` command-line tool, which does the actual
// searching. The panel never searches by itself, so the app and the CLI
// always give the same results.

import Foundation

final class Engine {
    /// Most results shown at once.
    static let limit = 60

    /// Path to the snapfind binary inside this app bundle.
    let binary: URL

    private var current: Process?
    private var generation = 0
    private let queue = DispatchQueue(label: "snapfind.engine")

    init?() {
        let url = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/snapfind")
        guard FileManager.default.isExecutableFile(atPath: url.path) else { return nil }
        binary = url
    }

    /// Searches for `text`, inside `folder` if given. Cancels any search
    /// still running. `done` is called on the main thread, and only for the
    /// newest search.
    /// `done` receives the results and, if the search failed, a message
    /// from snapfind explaining why (for example a missing permission).
    func search(
        _ text: String, in folder: URL?, limit: Int = Engine.limit, done: @escaping ([URL], String?) -> Void
    ) {
        generation += 1
        let gen = generation
        // terminate() on a process that has not started yet would raise.
        if let running = current, running.isRunning { running.terminate() }
        current = nil

        let words = text.split(whereSeparator: \.isWhitespace).map(String.init)
        guard !words.isEmpty else {
            done([], nil)
            return
        }

        var args = ["--print0", "--limit", String(limit)]
        if let folder {
            args += ["--in", folder.path]
        }
        // `--` so a search like "-draft" is treated as text, not an option.
        args.append("--")
        args += words

        let process = Process()
        process.executableURL = binary
        process.arguments = args
        let pipe = Pipe()
        let errPipe = Pipe()
        process.standardOutput = pipe
        process.standardError = errPipe
        process.standardInput = FileHandle.nullDevice
        current = process

        queue.async {
            do {
                try process.run()
            } catch {
                DispatchQueue.main.async { if gen == self.generation { done([], "Could not run search engine") } }
                return
            }
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
            process.waitUntilExit()
            // Exit status 2 means an error; its message is on stderr.
            var failure: String?
            if process.terminationReason == .exit, process.terminationStatus == 2 {
                failure = String(data: errData, encoding: .utf8)?
                    .split(separator: "\n").first
                    .map { $0.replacingOccurrences(of: "snapfind: ", with: "") }
            }
            let urls = data.split(separator: 0).compactMap { chunk -> URL? in
                guard let path = String(data: Data(chunk), encoding: .utf8) else { return nil }
                return URL(fileURLWithPath: path)
            }
            DispatchQueue.main.async {
                if gen == self.generation { done(urls, failure) }
            }
        }
    }

    /// Stops any running search; its results are dropped.
    func cancel() {
        generation += 1
        if let running = current, running.isRunning { running.terminate() }
        current = nil
    }

    /// Opens all results in a Finder window (a smart folder) via `snapfind --finder`.
    func showAllInFinder(_ text: String, in folder: URL?) {
        let words = text.split(whereSeparator: \.isWhitespace).map(String.init)
        guard !words.isEmpty else { return }
        var args = ["--finder"]
        if let folder { args += ["--in", folder.path] }
        args.append("--")
        args += words
        let process = Process()
        process.executableURL = binary
        process.arguments = args
        try? process.run()
        process.waitUntilExit()
    }
}
