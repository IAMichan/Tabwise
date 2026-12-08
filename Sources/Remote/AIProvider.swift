import Foundation

/// A model outside this app that autocomplete can write with: a model API with your key, a server on this Mac (Ollama,
/// LM Studio), or your Claude or ChatGPT subscription through Claude Code or Codex (`AgentCLI`). The same providers as
/// Nook's brain offers.
enum AIProvider: String, CaseIterable, Identifiable {
    case claude, openai, gemini, grok, mistral, groq, openrouter, deepseek, qwen, moonshot, ollama, lmstudio
    case claudeCode, codexCLI

    var id: String { rawValue }

    var title: String {
        switch self {
        case .claude: return "Claude"
        case .openai: return "OpenAI"
        case .gemini: return "Google Gemini"
        case .grok: return "Grok (xAI)"
        case .mistral: return "Mistral"
        case .groq: return "Groq"
        case .openrouter: return "OpenRouter"
        case .deepseek: return "DeepSeek"
        case .qwen: return "Qwen"
        case .moonshot: return "Moonshot (Kimi)"
        case .ollama: return tr("autocomplete.remote.onThisMac", "Ollama")
        case .lmstudio: return tr("autocomplete.remote.onThisMac", "LM Studio")
        case .claudeCode: return tr("autocomplete.remote.claudeCode")
        case .codexCLI: return tr("autocomplete.remote.codex")
        }
    }

    var isLocalServer: Bool { self == .ollama || self == .lmstudio }
    var needsKey: Bool { !isLocalServer && !isSubscription }

    /// The agent's program for a subscription; nil for an API.
    var cliCommand: String? {
        switch self {
        case .claudeCode: return "claude"
        case .codexCLI: return "codex"
        default: return nil
        }
    }

    var isSubscription: Bool { cliCommand != nil }

    /// Whether what you type leaves this Mac with it.
    var leavesMac: Bool { !isLocalServer }

    /// The Keychain account of its API key.
    var keyAccount: String { "api-key." + rawValue }

    var keyPlaceholder: String {
        switch self {
        case .claude: return "sk-ant-…"
        case .openai: return "sk-…"
        case .grok: return "xai-…"
        case .groq: return "gsk_…"
        case .openrouter: return "sk-or-…"
        default: return tr("autocomplete.remote.keyPlaceholder")
        }
    }

    /// Where to get a key, or the program.
    var keyURL: URL? {
        switch self {
        case .claude: return URL(string: "https://console.anthropic.com/settings/keys")
        case .openai: return URL(string: "https://platform.openai.com/api-keys")
        case .gemini: return URL(string: "https://aistudio.google.com/apikey")
        case .grok: return URL(string: "https://console.x.ai")
        case .mistral: return URL(string: "https://console.mistral.ai/api-keys")
        case .groq: return URL(string: "https://console.groq.com/keys")
        case .openrouter: return URL(string: "https://openrouter.ai/settings/keys")
        case .deepseek: return URL(string: "https://platform.deepseek.com/api_keys")
        case .qwen: return URL(string: "https://dashscope.console.aliyun.com/apiKey")
        case .moonshot: return URL(string: "https://platform.moonshot.ai/console/api-keys")
        case .ollama: return URL(string: "https://ollama.com/download")
        case .lmstudio: return URL(string: "https://lmstudio.ai")
        case .claudeCode: return URL(string: "https://claude.com/product/claude-code")
        case .codexCLI: return URL(string: "https://github.com/openai/codex")
        }
    }

    var baseURL: String {
        switch self {
        case .claude, .claudeCode: return "https://api.anthropic.com/v1"
        case .openai, .codexCLI: return "https://api.openai.com/v1"
        case .gemini: return "https://generativelanguage.googleapis.com/v1beta/openai"
        case .grok: return "https://api.x.ai/v1"
        case .mistral: return "https://api.mistral.ai/v1"
        case .groq: return "https://api.groq.com/openai/v1"
        case .openrouter: return "https://openrouter.ai/api/v1"
        case .deepseek: return "https://api.deepseek.com/v1"
        case .qwen: return "https://dashscope-intl.aliyuncs.com/compatible-mode/v1"
        case .moonshot: return "https://api.moonshot.ai/v1"
        case .ollama: return "http://localhost:11434/v1"
        case .lmstudio: return "http://localhost:1234/v1"
        }
    }

    /// A fast model: a suggestion has to come while you still type. Empty: the server's or the agent's own default.
    var defaultModel: String {
        switch self {
        case .claude: return "claude-haiku-5-5"
        case .claudeCode: return "haiku"
        case .codexCLI, .lmstudio: return ""
        case .openai: return "gpt-4.1-mini"
        case .gemini: return "gemini-2.5-flash"
        case .grok: return "grok-3-mini"
        case .mistral: return "mistral-small-latest"
        case .groq: return "llama-3.1-8b-instant"
        case .openrouter: return "google/gemini-2.5-flash"
        case .deepseek: return "deepseek-chat"
        case .qwen: return "qwen-turbo"
        case .moonshot: return "kimi-k2-turbo-preview"
        case .ollama: return "llama3.2"
        }
    }

    var suggestedModels: [String] {
        switch self {
        case .claude: return ["claude-haiku-5-5", "claude-sonnet-5-5"]
        case .claudeCode: return ["haiku", "sonnet"]
        case .codexCLI, .ollama, .lmstudio: return []
        case .openai: return ["gpt-4.1-mini", "gpt-4.1-nano", "gpt-4o-mini"]
        case .gemini: return ["gemini-2.5-flash", "gemini-2.5-flash-lite"]
        case .grok: return ["grok-3-mini"]
        case .mistral: return ["mistral-small-latest", "ministral-8b-latest"]
        case .groq: return ["llama-3.1-8b-instant", "llama-3.3-70b-versatile"]
        case .openrouter: return ["google/gemini-2.5-flash", "anthropic/claude-haiku-5-5", "openai/gpt-4.1-mini"]
        case .deepseek: return ["deepseek-chat"]
        case .qwen: return ["qwen-turbo", "qwen-plus"]
        case .moonshot: return ["kimi-k2-turbo-preview", "moonshot-v1-8k"]
        }
    }

    /// How long to wait after the last key before asking: an API costs a request and takes a moment, so only once you pause;
    /// starting an agent takes seconds, so only once you really pause.
    var pauseNanoseconds: UInt64 {
        if isSubscription { return 700_000_000 }
        return isLocalServer ? 150_000_000 : 450_000_000
    }

    /// The API key from the Keychain; nil without one.
    var key: String? { needsKey ? SecretStore.read(keyAccount) : nil }

    /// Whether it can answer as far as this Mac knows: a key when it needs one.
    var isReady: Bool { !needsKey || key != nil }
}
