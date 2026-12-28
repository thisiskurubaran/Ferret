// Ferret's actions for Apple's Shortcuts app. Each one hands a request to Rust as JSON and
// shows the answer; all decisions are made there.

import AppIntents
import Foundation

public typealias Handler = @convention(c) (UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?

/// Set once at start, before macOS can run an action.
nonisolated(unsafe) private var handler: Handler?

/// Called by Rust when Ferret starts. The handler returns memory from `malloc`.
@_cdecl("ferret_shortcuts_start")
public func start(_ f: @escaping Handler) {
    handler = f
}

private struct Request: Encodable {
    var action: String
    var text: String?
    var limit: Int?
    var paths: [String]?
    var plan: String?
}

private struct Answer: Decodable {
    var error: String?
    var message: String?
    var paths: [String]?
    var plan: String?
}

private struct Problem: Error, CustomLocalizedStringResourceConvertible {
    var text: String
    var localizedStringResource: LocalizedStringResource { "\(text)" }
}

private func ask(_ request: Request) async throws -> Answer {
    let json = String(decoding: try JSONEncoder().encode(request), as: UTF8.self)
    // Searching and moving files take time, so they stay off the shared threads.
    let raw: String? = await withCheckedContinuation { done in
        DispatchQueue.global(qos: .userInitiated).async {
            guard let answer = handler.flatMap({ f in json.withCString { f($0) } }) else {
                return done.resume(returning: nil)
            }
            defer { free(answer) }
            done.resume(returning: String(cString: answer))
        }
    }
    guard let raw else { throw Problem(text: "Ferret is still starting. Try again.") }
    let answer = try JSONDecoder().decode(Answer.self, from: Data(raw.utf8))
    if let error = answer.error { throw Problem(text: error) }
    return answer
}

struct SearchFiles: AppIntent {
    static let title: LocalizedStringResource = "Search Files"
    static let description = IntentDescription(
        "Finds files by name and contents in the folders Ferret searches.")

    @Parameter(title: "Text")
    var text: String

    @Parameter(title: "Limit", default: 20, inclusiveRange: (1, 200))
    var limit: Int

    static var parameterSummary: some ParameterSummary {
        Summary("Search files for \(\.$text)") { \.$limit }
    }

    func perform() async throws -> some IntentResult & ReturnsValue<[IntentFile]> {
        let answer = try await ask(Request(action: "search", text: text, limit: limit))
        let files = (answer.paths ?? []).map { IntentFile(fileURL: URL(fileURLWithPath: $0)) }
        return .result(value: files)
    }
}

struct TagFiles: AppIntent {
    static let title: LocalizedStringResource = "Tag Files"
    static let description = IntentDescription(
        "Adds a tag to files. It can be undone in Ferret under History.")

    @Parameter(title: "Files", supportedTypeIdentifiers: ["public.item"])
    var files: [IntentFile]

    @Parameter(title: "Tag")
    var tag: String

    static var parameterSummary: some ParameterSummary {
        Summary("Tag \(\.$files) with \(\.$tag)")
    }

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        let paths = files.compactMap { $0.fileURL?.path }
        guard paths.count == files.count else {
            throw Problem(text: "Only files on this Mac can be tagged.")
        }
        let answer = try await ask(Request(action: "tag", text: tag, paths: paths))
        return .result(value: answer.message ?? "")
    }
}

struct OrganizeFiles: AppIntent {
    static let title: LocalizedStringResource = "Organize Files"
    static let description = IntentDescription(
        "Runs your organizing rules after asking. It can be undone in Ferret under History.")

    func perform() async throws -> some IntentResult & ReturnsValue<String> {
        let preview = try await ask(Request(action: "organize_preview"))
        guard let plan = preview.plan else {
            return .result(value: preview.message ?? "")
        }
        try await requestConfirmation(result: .result(dialog: "\(preview.message ?? "")"))
        let answer = try await ask(Request(action: "organize", plan: plan))
        return .result(value: answer.message ?? "")
    }
}
