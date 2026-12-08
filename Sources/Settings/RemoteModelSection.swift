import SwiftUI

/// Settings › General › a model outside this Mac: which provider and model write the suggestions, the API key (kept in the
/// Keychain), a test, and plainly what leaves the Mac with each suggestion.
struct RemoteModelSection: View {
    @ObservedObject private var store = AutocompleteStore.shared
    @ObservedObject private var autocomplete = AutocompleteController.shared
    @State private var key = ""
    @State private var keySaved = false
    @State private var testing = false
    @State private var result: (ok: Bool, text: String)?
    @State private var agentPath: String??

    /// The setting for a provider and model ("api:<provider>:<model>").
    static func stored(_ provider: AIProvider, model: String) -> String {
        CompletionSource.remote(provider: provider, model: model).identity
    }

    private static let apis: [AIProvider] = [.claude, .openai, .gemini, .grok, .mistral, .groq, .openrouter, .deepseek, .qwen, .moonshot]
    private static let servers: [AIProvider] = [.ollama, .lmstudio]
    private static let subscriptions: [AIProvider] = [.claudeCode, .codexCLI]

    private var choice: (provider: AIProvider, model: String) {
        CompletionSource.remote(stored: store.prefs.modelPath) ?? (.claude, AIProvider.claude.defaultModel)
    }

    var body: some View {
        let provider = choice.provider
        Section {
            Picker(tr("autocomplete.remote.provider"), selection: providerBinding) {
                Section(tr("autocomplete.remote.apis")) { ForEach(Self.apis) { Text($0.title).tag($0) } }
                Section(tr("autocomplete.remote.servers")) { ForEach(Self.servers) { Text($0.title).tag($0) } }
                Section(tr("autocomplete.remote.subscriptions")) { ForEach(Self.subscriptions) { Text($0.title).tag($0) } }
            }
            LabeledContent(tr("autocomplete.remote.model")) {
                HStack {
                    TextField("", text: modelBinding, prompt: Text(provider.defaultModel.isEmpty ? tr("autocomplete.remote.defaultModel") : provider.defaultModel))
                        .labelsHidden()
                        .settingsField()
                        .frame(maxWidth: 260)
                    if !provider.suggestedModels.isEmpty {
                        Menu {
                            ForEach(provider.suggestedModels, id: \.self) { name in
                                Button(name) { modelBinding.wrappedValue = name }
                            }
                        } label: {
                            Image(icon: "chevron.down")
                        }
                        .menuStyle(.borderlessButton)
                        .fixedSize()
                    }
                }
            }
            if provider.needsKey { keyRow(provider) }
            if provider.isSubscription { agentRow(provider) }
            LabeledContent {
                HStack {
                    if testing { ProgressView().controlSize(.small) }
                    Button(tr("autocomplete.remote.test")) { test(provider) }.disabled(testing || !provider.isReady)
                }
            } label: {
                if let result {
                    Text(result.text).foregroundStyle(result.ok ? TabwiseTheme.textSecondary : Color.red).lineLimit(3)
                } else {
                    Text(tr("autocomplete.remote.testDetail")).foregroundStyle(TabwiseTheme.textSecondary)
                }
            }
            SettingNote(provider.leavesMac ? tr("autocomplete.remote.privacy", provider.title) : tr("autocomplete.remote.privacyLocal", provider.title),
                        tone: provider.leavesMac ? .warning : .info)
            SettingNote(tr(provider.isSubscription ? "autocomplete.remote.slowAgent" : "autocomplete.remote.costs"))
        } header: {
            SettingsSectionTitle(tr("autocomplete.remote.title"), info: tr("autocomplete.remote.info"))
        }
        .onAppear { load(provider) }
        .onChange(of: provider) { _, new in load(new) }
    }

    private func keyRow(_ provider: AIProvider) -> some View {
        LabeledContent {
            HStack {
                SecureField("", text: $key, prompt: Text(provider.keyPlaceholder))
                    .labelsHidden()
                    .settingsField()
                    .frame(maxWidth: 260)
                    .onSubmit { saveKey(provider) }
                    .onChange(of: key) { _, _ in keySaved = false }
                Button(keySaved ? tr("autocomplete.remote.keySaved") : tr("button.save")) { saveKey(provider) }
                    .disabled(keySaved)
            }
        } label: {
            VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xxs) {
                Text(tr("autocomplete.remote.key"))
                if let url = provider.keyURL {
                    Link(tr("autocomplete.remote.getKey"), destination: url).font(TabwiseTheme.TextStyle.detail)
                }
            }
        }
    }

    @ViewBuilder
    private func agentRow(_ provider: AIProvider) -> some View {
        switch agentPath {
        case .none:
            BusyLine(tr("autocomplete.remote.agentLooking"))
        case .some(.some(let path)):
            StatusRow(title: tr("autocomplete.remote.agentFound"), detail: path, state: .done) { EmptyView() }
        case .some(.none):
            StatusRow(title: tr("autocomplete.remote.agentMissing", provider.cliCommand ?? ""), detail: tr("autocomplete.remote.agentMissingDetail"),
                      state: .warning) {
                HStack {
                    if let url = provider.keyURL { Link(tr("autocomplete.remote.install"), destination: url) }
                    Button(tr("autocomplete.rescan")) { findAgent(provider, again: true) }
                }
            }
        }
    }

    // MARK: Changing

    private var providerBinding: Binding<AIProvider> {
        Binding {
            choice.provider
        } set: { provider in
            guard provider != choice.provider else { return }
            store.prefs.modelPath = Self.stored(provider, model: provider.defaultModel)
        }
    }

    private var modelBinding: Binding<String> {
        Binding {
            choice.model
        } set: { model in
            store.prefs.modelPath = Self.stored(choice.provider, model: model.trimmingCharacters(in: .whitespacesAndNewlines))
        }
    }

    private func load(_ provider: AIProvider) {
        result = nil
        key = provider.key ?? ""
        keySaved = !key.isEmpty
        if provider.isSubscription { findAgent(provider, again: false) }
    }

    private func saveKey(_ provider: AIProvider) {
        SecretStore.write(key, account: provider.keyAccount)
        key = provider.key ?? ""
        keySaved = !key.isEmpty
        result = nil
        autocomplete.refresh()
    }

    private func findAgent(_ provider: AIProvider, again: Bool) {
        guard let command = provider.cliCommand else { return }
        agentPath = nil
        Task {
            if again { await AgentLocator.shared.reset() }
            let found = await AgentLocator.shared.path(command)
            if choice.provider == provider { agentPath = .some(found) }
        }
    }

    private func test(_ provider: AIProvider) {
        testing = true
        result = nil
        let model = choice.model
        Task {
            defer { testing = false }
            if provider.isSubscription {
                let prompt = "Reply with a JSON object whose \"text\" is the single word OK."
                if let answer = await AgentCLI.answer(provider, model: model, prompt: prompt) {
                    result = (true, tr("autocomplete.remote.testOK", answer.trimmingCharacters(in: .whitespacesAndNewlines)))
                } else {
                    result = (false, tr("autocomplete.remote.testAgentFailed"))
                }
                return
            }
            do {
                let answer = try await TextGeneratorAPI.test(provider: provider, model: model.isEmpty ? provider.defaultModel : model,
                                                             key: provider.key)
                result = (true, tr("autocomplete.remote.testOK", String(answer.prefix(60))))
            } catch {
                result = (false, error.localizedDescription)
            }
        }
    }
}
