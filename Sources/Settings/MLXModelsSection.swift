import SwiftUI

/// Settings › General › MLX models: the MLX models autocomplete can write with. A model Nook's brain already downloaded is
/// on this Mac and listed as such; another one downloads here. Folded away: a GGUF model is the usual choice.
struct MLXModelsSection: View {
    @ObservedObject private var models = EmbeddedModel.shared
    @ObservedObject private var installs = MLXInstalls.shared
    @ObservedObject private var store = AutocompleteStore.shared
    @ObservedObject private var autocomplete = AutocompleteController.shared

    var body: some View {
        let here = ModelAdvisor.catalog.filter { models.installed.contains($0.id) }
        SettingsFold(tr("autocomplete.mlx.title"), summary: tr("autocomplete.mlx.summary", here.count),
                     keys: ["autocomplete.mlx.title"]) {
            SettingNote(tr("autocomplete.mlx.detail"))
            ForEach(ModelAdvisor.catalog) { option in row(option) }
            if let error = installs.error { SettingNote(error, tone: .error) }
        }
    }

    private func row(_ option: LocalModelOption) -> some View {
        let onMac = models.installed.contains(option.id)
        let identity = CompletionSource.brainPrefix + option.id
        let inUse = autocomplete.activeModel?.identity == identity
        return LabeledContent {
            HStack {
                if installs.downloading == option.id {
                    ProgressView(value: installs.progress).frame(width: 80)
                    Button(tr("button.cancel")) { installs.cancel() }
                } else if onMac {
                    if inUse {
                        InUseLabel(tr("autocomplete.download.inUse"))
                    } else {
                        Button(tr("autocomplete.use")) {
                            store.prefs.modelPath = identity
                            autocomplete.refresh()
                        }
                    }
                    if models.ownsDownload(option.id) {
                        ConfirmedButton(symbol: "trash", title: tr("autocomplete.mlx.remove"),
                                        question: tr("confirm.remove", option.title)) {
                            installs.remove(option.id)
                        }
                        .labelled(tr("autocomplete.mlx.remove"))
                        .buttonStyle(.tabwiseBorderless)
                    }
                } else {
                    Button(tr("autocomplete.download")) { installs.install(option.id) }
                        .disabled(installs.downloading != nil)
                }
            }
        } label: {
            VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xxs) {
                Text(option.title)
                Text(detail(option, onMac: onMac))
                    .font(TabwiseTheme.TextStyle.detail)
                    .foregroundStyle(TabwiseTheme.textSecondary)
            }
        }
    }

    private func detail(_ option: LocalModelOption, onMac: Bool) -> String {
        var parts = ["\(String(format: "%.1f", option.sizeGB)) GB"]
        if onMac {
            parts.append(models.ownsDownload(option.id) ? tr("autocomplete.mlx.downloaded") : tr("autocomplete.mlx.shared"))
        } else if !option.fits {
            parts.append(tr("autocomplete.download.tooBig", option.minMemoryGB))
        }
        return parts.joined(separator: " · ")
    }
}

/// The MLX download that runs from Settings: one at a time, with its progress; it goes on while Settings is closed.
@MainActor
final class MLXInstalls: ObservableObject {
    static let shared = MLXInstalls()

    @Published private(set) var downloading: String?
    @Published private(set) var progress: Double = 0
    @Published private(set) var error: String?
    private var task: Task<Void, Never>?

    func install(_ id: String) {
        guard downloading == nil else { return }
        downloading = id
        progress = 0
        error = nil
        task = Task { [weak self] in
            do {
                try await EmbeddedModel.shared.install(id) { fraction in
                    Task { @MainActor in self?.progress = fraction }
                }
                AutocompleteController.shared.refresh()
            } catch is CancellationError {
            } catch {
                if !Task.isCancelled { self?.error = error.localizedDescription }
            }
            self?.downloading = nil
            self?.task = nil
        }
    }

    func cancel() {
        task?.cancel()
        task = nil
        downloading = nil
    }

    func remove(_ id: String) {
        do {
            try EmbeddedModel.shared.remove(id)
            if AutocompleteStore.shared.prefs.modelPath == CompletionSource.brainPrefix + id, !EmbeddedModel.shared.installed.contains(id) {
                AutocompleteStore.shared.prefs.modelPath = ""
            }
            AutocompleteController.shared.refresh()
        } catch {
            self.error = error.localizedDescription
        }
    }
}
