import Foundation

/// Autocomplete on a model outside this app (`AIProvider`): a model API with your key, Ollama or LM Studio, or your
/// subscription through Claude Code or Codex. It asks once typing pauses (`AIProvider.pauseNanoseconds`), one request at a
/// time: a newer key or `cancel()` stops the one before, also at the other end (a server on this Mac would go on writing it and
/// answer the next one later). It reads the same prompt as a model on this Mac (instructions,
/// facts about you, the window and the screen around the field) and answers with the text written back and its
/// continuation (`RemoteCompletion`). It writes no candidates side by side, no other words and nothing ahead: each of those
/// would be another request.
final class RemoteCompleter: CompletionEngine, @unchecked Sendable {
    let provider: AIProvider
    let model: String
    var identity: String { CompletionSource.remote(provider: provider, model: model).identity }
    var candidateLimit: Int { 1 }
    var isRemote: Bool { true }
    let following = CompletionFollowing()

    private let lock = NSLock()
    private var latest = 0
    /// The request under way.
    private var running: Task<String?, Never>?
    private let transport: TextGeneratorTransport

    init(provider: AIProvider, model: String, transport: TextGeneratorTransport = URLSessionTextTransport()) {
        self.provider = provider
        self.model = model
        self.transport = transport
    }

    func cancel() { _ = next() }

    /// Starts a new turn and stops the request of the one before it.
    private func next() -> Int {
        let (id, old) = lock.withLock { () -> (Int, Task<String?, Never>?) in
            latest += 1
            defer { running = nil }
            return (latest, running)
        }
        old?.cancel()
        return id
    }

    private func current(_ id: Int) -> Bool { lock.withLock { latest == id } && !Task.isCancelled }

    func complete(prompt: CompletionPrompt, options: CompletionOptions, partial: (@Sendable (String) -> Void)?,
                  branches: (@Sendable ([CompletionResult]) -> Void)?) async -> CompletionResult? {
        let id = next()
        following.start(id)
        defer { following.stop(id) }
        try? await Task.sleep(nanoseconds: provider.pauseNanoseconds)
        guard current(id) else { return nil }
        let typed = RemoteCompletion.typed(prompt)
        let request = RemoteCompletion.prompt(prompt)
        // Started under the lock, so a `cancel()` right now either keeps it from starting or finds it.
        let work = lock.withLock { () -> Task<String?, Never>? in
            guard latest == id else { return nil }
            running = Task { [self] in
                provider.isSubscription ? await AgentCLI.answer(provider, model: model, prompt: request) : await ask(request)
            }
            return running
        }
        guard let work else { return nil }
        let answer = await withTaskCancellationHandler { await work.value } onCancel: { work.cancel() }
        lock.withLock { if latest == id { running = nil } }
        guard let answer, current(id), let rest = RemoteCompletion.continuation(of: answer, before: typed) else { return nil }
        return CompletionResult(text: rest, truncated: false)
    }

    private func ask(_ prompt: String) async -> String? {
        do {
            let request = try TextGeneratorAPI.request(provider: provider, model: model.isEmpty ? provider.defaultModel : model,
                                                       key: provider.key, prompt: prompt, maxTokens: 400, timeout: 10)
            let (data, status) = try await transport.send(request)
            return try TextGeneratorAPI.answerText(provider: provider, data: data, status: status)
        } catch {
            if !(error is CancellationError), (error as? URLError)?.code != .cancelled {
                Log.autocomplete.info("suggestion from \(self.provider.rawValue, privacy: .public) failed: \(error.localizedDescription, privacy: .public)")
            }
            return nil
        }
    }

    /// Nothing to read ahead: an API keeps no cache between requests.
    func warm(prompt: CompletionPrompt) {}

    /// Other words would cost a request of their own for each selection: not offered.
    func alternatives(prompt: CompletionPrompt, excluding: String, followedBy: String, count: Int) async -> [String] { [] }

    /// An API has no word bonus; the earlier writing in the prompt carries the style.
    func setPersonalization(words: [String: Double], strength: Double) {}
}

/// The request to a chat model for the rest of a text, and its answer. The model answers with the end of the text written
/// back and its continuation: an API trims the spaces around its answer, and echoing the text is what keeps the space (or
/// none, in the middle of a word) between what you typed and what comes next.
enum RemoteCompletion {
    /// Characters of the text so far that the model reads (and writes back): enough for the sentence and the one before.
    static let textLength = 400

    /// The text typed so far, with the space after it when one was typed (`CompletionPrompt.typedSpace`).
    static func typed(_ prompt: CompletionPrompt) -> String { prompt.text + (prompt.typedSpace ? " " : "") }

    static func prompt(_ prompt: CompletionPrompt) -> String {
        var lines = [
            "Someone is typing a text.",
            "Guess how it goes on: a few words, at most the end of the sentence, in the same language and style.",
            "Answer with the TEXT below written out exactly as it is, character for character, followed directly by your continuation.",
            "No quotes, no explanation. If you cannot guess, answer with the TEXT unchanged.",
        ]
        let context = prompt.context.trimmingCharacters(in: .whitespacesAndNewlines)
        if !context.isEmpty { lines.append("\nWhat you know about the writer and where they write:\n" + context) }
        lines.append("\nTEXT:\n" + text(typed(prompt)))
        return lines.joined(separator: "\n")
    }

    /// The end of the text the model reads and writes back.
    static func text(_ before: String) -> String { String(before.suffix(textLength)) }

    /// The continuation in an answer to `prompt`: what follows the text it wrote back. A model that did not write it back whole
    /// is still understood when its answer starts with the last words; nil when it only repeated the text or answered
    /// something else.
    static func continuation(of answer: String, before: String) -> String? {
        var text = answer
        // A code fence or quotes around the whole answer.
        if text.hasPrefix("```") {
            text = text.split(separator: "\n", omittingEmptySubsequences: false).dropFirst().joined(separator: "\n")
            if let fence = text.range(of: "```", options: .backwards) { text = String(text[..<fence.lowerBound]) }
        }
        let typed = Self.text(before)
        let trimmedTyped = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        for quote in ["\"", "“", "'"] where text.hasPrefix(quote) && !trimmedTyped.hasPrefix(quote) {
            text.removeFirst()
            if text.hasSuffix(quote == "“" ? "”" : quote) { text.removeLast() }
        }
        var rest: Substring?
        if let range = text.range(of: typed, options: [.anchored]) {
            rest = text[range.upperBound...]
        } else if typed.last?.isWhitespace == true, let range = text.range(of: trimmedTyped, options: [.anchored]) {
            // The API took the space you typed off the end: what follows starts without it.
            rest = text[range.upperBound...].drop(while: { $0 == " " })
        } else {
            // Written back with small changes: find the last words where the answer has them.
            let tail = String(trimmedTyped.suffix(24))
            guard tail.count >= 4, let range = text.range(of: tail, options: [.backwards, .caseInsensitive]) else { return nil }
            rest = text[range.upperBound...]
            if typed.last?.isWhitespace == true { rest = rest?.drop(while: { $0 == " " }) }
        }
        guard let rest, rest.contains(where: { !$0.isWhitespace }) else { return nil }
        return String(rest)
    }
}
