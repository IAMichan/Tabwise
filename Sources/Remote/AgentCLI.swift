import Foundation

/// Your Claude or ChatGPT subscription for suggestions: Claude Code (`claude -p`) or Codex (`codex exec`) run headless for
/// one answer, the way Nook writes session titles with them. Locked down: no tools, no MCP servers, no hooks, no plugins,
/// none of your settings or project instructions, nothing saved, in an empty folder of their own. The answer is asked as a
/// JSON object with one field, `text`.
enum AgentCLI {
    static let system = TextGeneratorAPI.system

    /// The schema of the answer: the text written back with its continuation (see `RemoteCompletion.prompt`).
    static let schema: [String: Any] = [
        "type": "object", "properties": ["text": ["type": "string"]], "required": ["text"], "additionalProperties": false,
    ]

    /// A run that takes longer than this is no use for a suggestion: by then you typed on.
    static let timeout: TimeInterval = 25

    /// `claude -p` that only answers: a small model, a one-line system prompt, the schema, no user settings or CLAUDE.md
    /// (`--setting-sources local`), no tools, no slash commands, no MCP servers, no hooks and no saved transcript. The prompt
    /// goes on stdin.
    static func claudeArguments(model: String) -> [String] {
        ["-p", "--output-format", "json", "--json-schema", json(schema), "--model", model.isEmpty ? "haiku" : model,
         "--system-prompt", system, "--setting-sources", "local",
         "--settings", #"{"disableAllHooks":true}"#, "--tools", "", "--disable-slash-commands", "--strict-mcp-config",
         "--permission-mode", "dontAsk", "--no-session-persistence"]
    }

    /// `codex exec` that only answers: none of your config, rules, plugins, apps, MCP servers or built-in tools; read-only,
    /// ephemeral, low effort, the schema and answer in files, the prompt on stdin.
    static func codexArguments(model: String, schemaPath: String, outputPath: String) -> [String] {
        ["exec", "--ignore-user-config", "--ignore-rules", "--ephemeral", "--skip-git-repo-check",
         "-s", "read-only",
         "--config", "features.plugins=false", "--config", "features.apps=false",
         "--config", "features.shell_tool=false", "--config", "features.unified_exec=false",
         "--config", "features.view_image=false", "--config", "features.multi_agent=false",
         "--config", #"web_search="disabled""#,
         "--config", "developer_instructions=" + tomlString(system),
         "--config", #"model_reasoning_effort="low""#]
            + (model.isEmpty ? [] : ["--model", model])
            + ["--output-schema", schemaPath, "--output-last-message", outputPath, "-"]
    }

    /// Claude Code's `--output-format json` reply: the `structured_output` of the result, or a JSON answer as its text.
    static func claudeAnswer(_ output: String) -> String? {
        let parsed = try? JSONSerialization.jsonObject(with: Data(output.utf8))
        let envelopes = (parsed as? [[String: Any]]) ?? (parsed as? [String: Any]).map { [$0] } ?? []
        let result = envelopes.last { ($0["type"] as? String) == "result" || $0["structured_output"] != nil }
        if let structured = result?["structured_output"] as? [String: Any] { return structured["text"] as? String }
        return (result?["result"] as? String).flatMap(text(inJSON:))
    }

    /// The `text` of a JSON object in an answer, also inside a ```json fence.
    static func text(inJSON answer: String) -> String? {
        guard let start = answer.firstIndex(of: "{"), let end = answer.lastIndex(of: "}"), start < end,
              let object = (try? JSONSerialization.jsonObject(with: Data(answer[start...end].utf8))) as? [String: Any] else { return nil }
        return object["text"] as? String
    }

    /// Writes the answer to `prompt` with the subscription's agent; nil when it is not installed, failed or took too long.
    static func answer(_ provider: AIProvider, model: String, prompt: String) async -> String? {
        guard let command = provider.cliCommand, let executable = await AgentLocator.shared.path(command) else { return nil }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("tabwise-\(UUID().uuidString)", isDirectory: true)
        guard (try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                                         attributes: [.posixPermissions: 0o700])) != nil else { return nil }
        defer { try? FileManager.default.removeItem(at: folder) }
        switch provider {
        case .claudeCode:
            guard let output = await run(executable, claudeArguments(model: model), input: prompt, in: folder) else { return nil }
            return claudeAnswer(output)
        case .codexCLI:
            let schemaFile = folder.appendingPathComponent("schema.json"), outputFile = folder.appendingPathComponent("answer.txt")
            guard (try? Data(json(schema).utf8).write(to: schemaFile)) != nil,
                  await run(executable, codexArguments(model: model, schemaPath: schemaFile.path, outputPath: outputFile.path),
                            input: prompt, in: folder) != nil,
                  let written = try? String(contentsOf: outputFile, encoding: .utf8) else { return nil }
            return text(inJSON: written)
        default:
            return nil
        }
    }

    /// Runs the program with `input` on stdin and returns its stdout; nil when it failed, took longer than `timeout`, or the
    /// task was cancelled (the program is stopped then).
    private static func run(_ executable: String, _ arguments: [String], input: String, in folder: URL) async -> String? {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments
        process.currentDirectoryURL = folder
        process.environment = environment(for: executable)
        let stdin = Pipe(), stdout = Pipe()
        process.standardInput = stdin
        process.standardOutput = stdout
        process.standardError = FileHandle.nullDevice
        return await withTaskCancellationHandler {
            await withCheckedContinuation { (continuation: CheckedContinuation<String?, Never>) in
                // Cancelled before it started: `onCancel` found nothing to stop.
                guard !Task.isCancelled, (try? process.run()) != nil else {
                    continuation.resume(returning: nil)
                    return
                }
                DispatchQueue.global().asyncAfter(deadline: .now() + timeout) {
                    if process.isRunning { process.terminate() }
                }
                DispatchQueue.global(qos: .userInitiated).async {
                    stdin.fileHandleForWriting.write(Data(input.utf8))
                    try? stdin.fileHandleForWriting.close()
                    // Read to the end while it runs: a full pipe would make it wait for us forever.
                    let data = stdout.fileHandleForReading.readDataToEndOfFile()
                    process.waitUntilExit()
                    continuation.resume(returning: process.terminationStatus == 0 ? String(decoding: data, as: UTF8.self) : nil)
                }
            }
        } onCancel: {
            if process.isRunning { process.terminate() }
        }
    }

    /// The app's environment with the folders agents and their runtimes (node) are usually installed in on PATH: an app
    /// started from the Finder does not get your shell's PATH.
    static func environment(for executable: String) -> [String: String] {
        var environment = ProcessInfo.processInfo.environment
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        let extra = [(executable as NSString).deletingLastPathComponent] + AgentLocator.folders(home: home)
        let current = (environment["PATH"] ?? "/usr/bin:/bin:/usr/sbin:/sbin").split(separator: ":").map(String.init)
        var seen = Set<String>()
        environment["PATH"] = (extra + current).filter { seen.insert($0).inserted }.joined(separator: ":")
        return environment
    }

    static func json(_ object: Any) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys]) else { return "{}" }
        return String(decoding: data, as: UTF8.self)
    }

    /// A TOML basic string (JSON's string escaping is valid TOML).
    static func tomlString(_ text: String) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: [text], options: [.withoutEscapingSlashes]) else { return "\"\"" }
        let array = String(decoding: data, as: UTF8.self)
        return String(array.dropFirst().dropLast())
    }
}

/// Finds an agent's program on this Mac: in the usual install folders, else through your login shell (nvm, asdf and the
/// like), asked once and off the main thread.
actor AgentLocator {
    static let shared = AgentLocator()

    private var found: [String: String?] = [:]

    static func folders(home: String) -> [String] {
        ["\(home)/.local/bin", "\(home)/.claude/local", "/opt/homebrew/bin", "/usr/local/bin", "\(home)/.npm-global/bin",
         "\(home)/.bun/bin", "\(home)/.volta/bin", "\(home)/.cargo/bin"]
    }

    func path(_ command: String) async -> String? {
        if let cached = found[command] { return cached }
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        var hit = Self.folders(home: home).map { "\($0)/\(command)" }.first { FileManager.default.isExecutableFile(atPath: $0) }
        if hit == nil { hit = await Task.detached(priority: .utility) { Self.shellLookup(command) }.value }
        found[command] = .some(hit)
        return hit
    }

    /// Searches again, e.g. after installing an agent.
    func reset() { found = [:] }

    private nonisolated static func shellLookup(_ command: String) -> String? {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh")
        process.arguments = ["-lc", "command -v \(command)"]
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        guard (try? process.run()) != nil else { return nil }
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        let path = String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
            .components(separatedBy: .newlines).last ?? ""
        return path.hasPrefix("/") && FileManager.default.isExecutableFile(atPath: path) ? path : nil
    }
}
