import Foundation

/// How a provider's API takes a request for text: Anthropic's Messages API, or OpenAI's chat completions, which every other
/// API provider speaks.
enum TextWire: Equatable { case anthropicMessages, chatCompletions }

extension AIProvider {
    var textWire: TextWire { self == .claude ? .anthropicMessages : .chatCompletions }
}

/// Sends one request and hands back the body and status; a fake one in tests.
protocol TextGeneratorTransport: Sendable {
    func send(_ request: URLRequest) async throws -> (Data, Int)
}

struct URLSessionTextTransport: TextGeneratorTransport {
    func send(_ request: URLRequest) async throws -> (Data, Int) {
        let (data, response) = try await URLSession.shared.data(for: request)
        return (data, (response as? HTTPURLResponse)?.statusCode ?? 0)
    }
}

enum TextGeneratorError: Error, Equatable, LocalizedError {
    case badEndpoint
    case status(Int, String)
    case empty

    var errorDescription: String? {
        switch self {
        case .badEndpoint: return tr("autocomplete.remote.error.endpoint")
        case .status(let code, let message):
            switch code {
            case 401, 403: return tr("autocomplete.remote.error.key", message)
            case 404: return tr("autocomplete.remote.error.model", message)
            case 429: return tr("autocomplete.remote.error.rate")
            default: return tr("autocomplete.remote.error.status", code, message)
            }
        case .empty: return tr("autocomplete.remote.error.empty")
        }
    }
}

/// One request for text to a model API, the same way Nook asks for session titles: a one-line system prompt, the prompt as
/// the user's message, and the text of the answer.
enum TextGeneratorAPI {
    static let anthropicVersion = "2023-06-01"
    static let system = "You complete text that someone is typing. Follow the requested format exactly and add nothing else."

    static func request(provider: AIProvider, model: String, key: String?, prompt: String, maxTokens: Int,
                        timeout: TimeInterval) throws -> URLRequest {
        let anthropic = provider.textWire == .anthropicMessages
        guard let url = URL(string: provider.baseURL + (anthropic ? "/messages" : "/chat/completions")) else {
            throw TextGeneratorError.badEndpoint
        }
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.timeoutInterval = timeout
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        var body: [String: Any]
        if anthropic {
            request.setValue(key ?? "", forHTTPHeaderField: "x-api-key")
            request.setValue(anthropicVersion, forHTTPHeaderField: "anthropic-version")
            body = ["model": model, "max_tokens": maxTokens, "system": system, "temperature": 0.2,
                    "messages": [["role": "user", "content": prompt]]]
        } else {
            if let key, !key.isEmpty { request.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization") }
            body = ["messages": [["role": "system", "content": system], ["role": "user", "content": prompt]], "temperature": 0.2]
            // LM Studio answers with the model it has loaded when none is named.
            if !model.isEmpty { body["model"] = model }
            // OpenAI's newer models only take the newer name; the other services know the older one.
            body[provider == .openai ? "max_completion_tokens" : "max_tokens"] = maxTokens
        }
        request.httpBody = try JSONSerialization.data(withJSONObject: body, options: [.sortedKeys])
        return request
    }

    /// The answer's text without reasoning (`<think>…</think>`); throws for an error status or an empty answer.
    static func answerText(provider: AIProvider, data: Data, status: Int) throws -> String {
        let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
        guard (200..<300).contains(status) else {
            let error = object["error"]
            let message = ((error as? [String: Any])?["message"] as? String) ?? (error as? String)
                ?? String(decoding: data.prefix(200), as: UTF8.self)
            throw TextGeneratorError.status(status, message.trimmingCharacters(in: .whitespacesAndNewlines))
        }
        var text = ""
        if provider.textWire == .anthropicMessages {
            let blocks = (object["content"] as? [[String: Any]]) ?? []
            text = blocks.filter { ($0["type"] as? String) == "text" }.compactMap { $0["text"] as? String }.joined()
        } else if let message = ((object["choices"] as? [[String: Any]])?.first)?["message"] as? [String: Any] {
            if let content = message["content"] as? String {
                text = content
            } else if let parts = message["content"] as? [[String: Any]] {
                text = parts.compactMap { $0["text"] as? String }.joined()
            }
        }
        let clean = withoutThinking(text)
        guard clean.contains(where: { !$0.isWhitespace }) else { throw TextGeneratorError.empty }
        return clean
    }

    static func withoutThinking(_ text: String) -> String {
        var rest = text
        while let open = rest.range(of: "<think>") {
            guard let close = rest.range(of: "</think>", range: open.upperBound..<rest.endIndex) else {
                rest.removeSubrange(open.lowerBound..<rest.endIndex)
                break
            }
            rest.removeSubrange(open.lowerBound..<close.upperBound)
        }
        return rest.trimmingCharacters(in: .newlines)
    }

    /// Asks once with a short prompt, for the Test button in Settings.
    static func test(provider: AIProvider, model: String, key: String?,
                     transport: TextGeneratorTransport = URLSessionTextTransport()) async throws -> String {
        let request = try request(provider: provider, model: model, key: key, prompt: "Reply with the single word OK.",
                                  maxTokens: 20, timeout: 30)
        let (data, status) = try await transport.send(request)
        return try answerText(provider: provider, data: data, status: status)
    }
}
