import XCTest

final class RemoteCompletionTests: XCTestCase {
    func testTheContinuationKeepsTheSpaceOrItsAbsence() {
        XCTAssertEqual(RemoteCompletion.continuation(of: "Can you run the tests", before: "Can you"), " run the tests")
        XCTAssertEqual(RemoteCompletion.continuation(of: "Please implement the parser", before: "Please imple"), "ment the parser")
        // The API took the typed space off its answer.
        XCTAssertEqual(RemoteCompletion.continuation(of: "Can you run the tests", before: "Can you "), "run the tests")
        XCTAssertEqual(RemoteCompletion.continuation(of: "\"Can you run it\"", before: "Can you"), " run it", "quotes around it")
        XCTAssertEqual(RemoteCompletion.continuation(of: "```\nCan you run it\n```", before: "Can you"), " run it\n", "a code fence")
        XCTAssertNil(RemoteCompletion.continuation(of: "Can you", before: "Can you"), "only written back")
        XCTAssertNil(RemoteCompletion.continuation(of: "Sure! Here is a continuation.", before: "Can you"), "something else")
        // Written back with a small change at the start: the last words are found.
        XCTAssertEqual(RemoteCompletion.continuation(of: "can you check the build log first", before: "Can you check the build"),
                       " log first")
    }

    func testTheClippedTextIsWhatTheModelWritesBack() {
        let long = String(repeating: "word ", count: 200) + "and then"
        let typed = RemoteCompletion.text(long)
        XCTAssertEqual(typed.count, RemoteCompletion.textLength)
        XCTAssertEqual(RemoteCompletion.continuation(of: typed + " we ship it", before: long), " we ship it")
    }

    func testThePromptCarriesTheContextAndEndsWithTheTextAndTheTypedSpace() {
        let prompt = CompletionPrompt(context: "About the author:\nWrites short mails", text: "Hoi Anna, tot", typedSpace: true)
        let request = RemoteCompletion.prompt(prompt)
        XCTAssertTrue(request.contains("Writes short mails"))
        XCTAssertTrue(request.hasSuffix("TEXT:\nHoi Anna, tot "), "the space typed after the text is part of what is written back")
        XCTAssertEqual(RemoteCompletion.typed(prompt), "Hoi Anna, tot ")
        XCTAssertFalse(RemoteCompletion.prompt(CompletionPrompt(context: "", text: "Hi")).contains("What you know"))
    }

    func testAnthropicAndChatCompletionRequests() throws {
        let anthropic = try TextGeneratorAPI.request(provider: .claude, model: "claude-haiku-5-5", key: "sk-ant-x", prompt: "Hi",
                                                     maxTokens: 400, timeout: 10)
        XCTAssertEqual(anthropic.url?.absoluteString, "https://api.anthropic.com/v1/messages")
        XCTAssertEqual(anthropic.value(forHTTPHeaderField: "x-api-key"), "sk-ant-x")
        let body = try XCTUnwrap(JSONSerialization.jsonObject(with: XCTUnwrap(anthropic.httpBody)) as? [String: Any])
        XCTAssertEqual(body["model"] as? String, "claude-haiku-5-5")
        XCTAssertEqual(body["max_tokens"] as? Int, 400)

        let openai = try TextGeneratorAPI.request(provider: .openai, model: "gpt-4.1-mini", key: "sk-x", prompt: "Hi", maxTokens: 400, timeout: 10)
        XCTAssertEqual(openai.url?.absoluteString, "https://api.openai.com/v1/chat/completions")
        XCTAssertEqual(openai.value(forHTTPHeaderField: "Authorization"), "Bearer sk-x")
        let openBody = try XCTUnwrap(JSONSerialization.jsonObject(with: XCTUnwrap(openai.httpBody)) as? [String: Any])
        XCTAssertEqual(openBody["max_completion_tokens"] as? Int, 400, "OpenAI's newer models only take the newer name")

        let studio = try TextGeneratorAPI.request(provider: .lmstudio, model: "", key: nil, prompt: "Hi", maxTokens: 400, timeout: 10)
        let studioBody = try XCTUnwrap(JSONSerialization.jsonObject(with: XCTUnwrap(studio.httpBody)) as? [String: Any])
        XCTAssertNil(studioBody["model"], "LM Studio answers with the model it has loaded")
        XCTAssertNil(studio.value(forHTTPHeaderField: "Authorization"))
    }

    func testAnswersAreReadAndErrorsExplained() throws {
        let claude = Data(#"{"content":[{"type":"text","text":"Hoi Anna, tot morgen"}]}"#.utf8)
        XCTAssertEqual(try TextGeneratorAPI.answerText(provider: .claude, data: claude, status: 200), "Hoi Anna, tot morgen")
        let chat = Data(#"{"choices":[{"message":{"content":"<think>hmm</think>Hoi Anna, tot straks"}}]}"#.utf8)
        XCTAssertEqual(try TextGeneratorAPI.answerText(provider: .openai, data: chat, status: 200), "Hoi Anna, tot straks", "reasoning is taken out")
        let refused = Data(#"{"error":{"message":"invalid x-api-key"}}"#.utf8)
        XCTAssertThrowsError(try TextGeneratorAPI.answerText(provider: .claude, data: refused, status: 401)) { error in
            XCTAssertEqual(error as? TextGeneratorError, .status(401, "invalid x-api-key"))
        }
        XCTAssertThrowsError(try TextGeneratorAPI.answerText(provider: .openai, data: Data(#"{"choices":[]}"#.utf8), status: 200))
    }

    func testTheAgentsRunLockedDownAndTheirAnswersAreRead() {
        let claude = AgentCLI.claudeArguments(model: "")
        XCTAssertEqual(claude.first, "-p")
        XCTAssertTrue(claude.contains("--no-session-persistence"))
        XCTAssertEqual(claude[claude.firstIndex(of: "--model")! + 1], "haiku", "a fast model by default")
        XCTAssertEqual(claude[claude.firstIndex(of: "--tools")! + 1], "", "no tools")
        let codex = AgentCLI.codexArguments(model: "", schemaPath: "/s.json", outputPath: "/o.txt")
        XCTAssertTrue(codex.contains("--ephemeral"))
        XCTAssertFalse(codex.contains("--model"), "Codex picks your account's model when none is named")
        XCTAssertEqual(codex.last, "-", "the prompt goes on stdin")
        XCTAssertTrue(AgentCLI.codexArguments(model: "gpt-5", schemaPath: "/s", outputPath: "/o").contains("gpt-5"))

        let envelope = #"[{"type":"system"},{"type":"result","structured_output":{"text":"Hoi Anna, tot morgen"}}]"#
        XCTAssertEqual(AgentCLI.claudeAnswer(envelope), "Hoi Anna, tot morgen")
        XCTAssertEqual(AgentCLI.claudeAnswer(#"{"type":"result","result":"```json\n{\"text\":\"Hoi\"}\n```"}"#), "Hoi")
        XCTAssertNil(AgentCLI.claudeAnswer("not json"))
        XCTAssertEqual(AgentCLI.tomlString("say \"hi\"\nthen"), #""say \"hi\"\nthen""#)
    }

    func testTheEngineWaitsForAPauseAndANewerKeyDropsTheOlderRequest() async {
        let transport = FakeTransport(answer: #"{"choices":[{"message":{"content":"Hoi Anna, tot morgen"}}]}"#)
        let engine = RemoteCompleter(provider: .ollama, model: "llama3.2", transport: transport)
        XCTAssertTrue(engine.isRemote)
        XCTAssertEqual(engine.identity, "api:ollama:llama3.2")
        let options = CompletionOptions(maxWords: 5, eagerness: 0.5)
        let first = Task { await engine.complete(prompt: CompletionPrompt(context: "", text: "Hoi Anna,"), options: options, partial: nil) }
        try? await Task.sleep(nanoseconds: 20_000_000)
        let second = await engine.complete(prompt: CompletionPrompt(context: "", text: "Hoi Anna, tot"), options: options, partial: nil)
        let dropped = await first.value
        XCTAssertNil(dropped, "a newer key drops the request before it")
        XCTAssertEqual(second?.text, " morgen")
        XCTAssertEqual(transport.sent, 1, "only the last one was asked")
        let alternatives = await engine.alternatives(prompt: CompletionPrompt(context: "", text: "x"), excluding: "x", followedBy: "", count: 3)
        XCTAssertEqual(alternatives, [])
    }

    func testCancelAndANewerKeyStopTheRequestUnderWay() async {
        let transport = HangingTransport()
        let engine = RemoteCompleter(provider: .ollama, model: "llama3.2", transport: transport)
        let options = CompletionOptions(maxWords: 5, eagerness: 0.5)
        func ask(_ text: String) -> Task<CompletionResult?, Never> {
            Task { await engine.complete(prompt: CompletionPrompt(context: "", text: text), options: options, partial: nil) }
        }
        func wait(until done: () -> Bool) async {
            for _ in 0..<200 where !done() { try? await Task.sleep(nanoseconds: 10_000_000) }
        }
        let first = ask("Hoi")
        await wait { transport.counts.sent == 1 }
        let second = ask("Hoi A")
        let dropped = await first.value
        XCTAssertNil(dropped)
        XCTAssertEqual(transport.counts.stopped, 1, "a newer key stops the request before it")
        await wait { transport.counts.sent == 2 }
        XCTAssertEqual(transport.counts.sent, 2)
        engine.cancel()
        let cancelled = await second.value
        XCTAssertNil(cancelled)
        XCTAssertEqual(transport.counts.stopped, 2)
    }
}

/// A server that never answers: a request ends only when it is cancelled.
private final class HangingTransport: TextGeneratorTransport, @unchecked Sendable {
    private let lock = NSLock()
    private var sent = 0, stopped = 0

    var counts: (sent: Int, stopped: Int) { lock.withLock { (sent, stopped) } }

    func send(_ request: URLRequest) async throws -> (Data, Int) {
        lock.withLock { sent += 1 }
        do {
            try await Task.sleep(nanoseconds: 30_000_000_000)
        } catch {
            lock.withLock { stopped += 1 }
            throw error
        }
        return (Data(), 200)
    }
}

private final class FakeTransport: TextGeneratorTransport, @unchecked Sendable {
    private let lock = NSLock()
    private var count = 0
    let answer: String

    init(answer: String) { self.answer = answer }

    var sent: Int { lock.withLock { count } }

    func send(_ request: URLRequest) async throws -> (Data, Int) {
        lock.withLock { count += 1 }
        return (Data(answer.utf8), 200)
    }
}
