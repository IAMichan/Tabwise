import Foundation
import MLX
import MLXLLM
import MLXLMCommon
import MLXVLM
import MLXHuggingFace
import HuggingFace
import Tokenizers

/// An MLX model autocomplete can run (`BrainCompleter`): a chat model from the mlx-community builds on Hugging Face.
struct LocalModelOption: Identifiable, Equatable {
    /// The repository on Hugging Face.
    let id: String
    let title: String
    let sizeGB: Double
    /// Below this much memory the model stalls the Mac.
    let minMemoryGB: Int
    var family: ModelFamily = .other

    var fits: Bool { EmbeddedModel.memoryGB >= minMemoryGB }
}

/// The family a model belongs to: decides how a turn ends.
enum ModelFamily: Equatable {
    case qwen, gemma4, llama, other

    /// The end-of-turn markers the library only knows by repository name: a model loaded from a folder misses them and can
    /// run on past its answer without them.
    var stopTokens: Set<String> {
        switch self {
        case .qwen: return ["<|im_end|>"]
        case .gemma4: return ["<turn|>"]
        case .llama: return ["<|eot_id|>"]
        case .other: return []
        }
    }
}

enum ModelAdvisor {
    /// The MLX models offered in Settings, the same builds Nook's brain offers: a model Nook already downloaded is used as it
    /// is. Small first: autocomplete wants speed more than a large model's knowledge.
    static let catalog: [LocalModelOption] = [
        LocalModelOption(id: "mlx-community/Qwen3-4B-Instruct-2507-4bit", title: "Qwen 3 (4B)", sizeGB: 2.3, minMemoryGB: 8, family: .qwen),
        LocalModelOption(id: "mlx-community/Qwen3.5-4B-4bit", title: "Qwen 3.5 (4B)", sizeGB: 3.1, minMemoryGB: 8, family: .qwen),
        LocalModelOption(id: "mlx-community/Qwen2.5-3B-Instruct-4bit", title: "Qwen 2.5 (3B)", sizeGB: 1.9, minMemoryGB: 8, family: .qwen),
        LocalModelOption(id: "mlx-community/Llama-3.2-3B-Instruct-4bit", title: "Llama 3.2 (3B)", sizeGB: 1.8, minMemoryGB: 8, family: .llama),
        LocalModelOption(id: "mlx-community/Qwen3-8B-4bit", title: "Qwen 3 (8B)", sizeGB: 4.6, minMemoryGB: 16, family: .qwen),
        LocalModelOption(id: "mlx-community/Qwen3.5-9B-4bit", title: "Qwen 3.5 (9B)", sizeGB: 6.0, minMemoryGB: 16, family: .qwen),
        LocalModelOption(id: "mlx-community/Qwen2.5-7B-Instruct-4bit", title: "Qwen 2.5 (7B)", sizeGB: 4.3, minMemoryGB: 16, family: .qwen),
        LocalModelOption(id: "mlx-community/Meta-Llama-3.1-8B-Instruct-4bit", title: "Llama 3.1 (8B)", sizeGB: 4.5, minMemoryGB: 16, family: .llama),
        LocalModelOption(id: "mlx-community/gemma-4-12B-it-4bit", title: "Gemma 4 (12B)", sizeGB: 6.8, minMemoryGB: 16, family: .gemma4),
        LocalModelOption(id: "mlx-community/Qwen3.6-27B-4bit", title: "Qwen 3.6 (27B)", sizeGB: 16.1, minMemoryGB: 32, family: .qwen),
        LocalModelOption(id: "mlx-community/Qwen3-30B-A3B-Instruct-2507-4bit", title: "Qwen 3 (30B-A3B)", sizeGB: 17.2, minMemoryGB: 32, family: .qwen),
    ]
}

/// The MLX model in memory for autocomplete: which ones are on this Mac (downloaded here, by Nook, or in the Hugging Face
/// cache), downloading one, and loading it on the first suggestion. One model at a time; it leaves memory after a while
/// without typing, and at once when macOS runs low on memory.
@MainActor
final class EmbeddedModel: ObservableObject {
    static let shared = EmbeddedModel()

    nonisolated static let memoryGB = Int(ProcessInfo.processInfo.physicalMemory / 1_073_741_824)

    /// The catalog models on this Mac in full (see `ModelDownload.isOnDisk`).
    @Published private(set) var installed: Set<String> = []
    private var container: ModelContainer?
    private var loadedID: String?
    private var idleTask: Task<Void, Never>?
    private var loading: (id: String, task: Task<ModelContainer, Error>)?

    /// Idle time before the model leaves memory: loading it again costs seconds, at the moment you type.
    private static let idleSeconds: UInt64 = 5 * 60

    /// Autocomplete's prompt cache belongs to the model: it goes with it (see `BrainCompleter`).
    nonisolated static let didUnload = Notification.Name("tabwise.embeddedModel.didUnload")

    private init() {
        // By default MLX keeps a large cache of freed buffers; 64 MB is plenty for short autocomplete generations while
        // keeping the rest of the Mac responsive.
        Memory.cacheLimit = 64 * 1024 * 1024
        MemoryPressure.shared.register("embeddedModel") { [weak self] _ in Task { @MainActor in self?.unload() } }
        refreshInstalled()
    }

    /// Looks on disk again (after a download here or in Nook).
    func refreshInstalled() {
        let found = Set(ModelAdvisor.catalog.map(\.id).filter(ModelDownload.isOnDisk))
        if found != installed { installed = found }
    }

    func title(for id: String) -> String { ModelAdvisor.catalog.first { $0.id == id }?.title ?? id }

    /// The models autocomplete can choose, in catalog order.
    var autocompleteModels: [(id: String, title: String)] {
        ModelAdvisor.catalog.filter { installed.contains($0.id) }.map { ($0.id, $0.title) }
    }

    // MARK: Installing

    /// Downloads the model (when it is not on this Mac yet) and loads it once, so a broken download shows here and not on the
    /// first key.
    func install(_ id: String, progress: @escaping @Sendable (Double) -> Void) async throws {
        _ = try await load(id, progress: progress)
        refreshInstalled()
        installed.insert(id)
        scheduleUnload()
    }

    /// Deletes this app's copy of the model; one in Nook's folder or the Hugging Face cache stays (and stays usable).
    func remove(_ id: String) throws {
        if loadedID == id { unload() }
        try ModelDownload.remove(id)
        refreshInstalled()
    }

    /// Whether removing deletes anything: only this app's own download can be removed here.
    func ownsDownload(_ id: String) -> Bool {
        FileManager.default.fileExists(atPath: ModelDownload.directory(for: id).path)
    }

    // MARK: Autocomplete

    /// The model for a suggestion, loaded on first use. Nil when it is not on this Mac.
    func completionContainer(_ id: String) async throws -> ModelContainer? {
        guard installed.contains(id) else { return nil }
        idleTask?.cancel()
        let loaded = try await load(id)
        scheduleUnload()
        return loaded
    }

    /// Loads the model ahead of the first key (autocomplete turned on, or the model chosen).
    func preloadForAutocomplete(_ id: String) {
        guard installed.contains(id), loadedID != id else { return }
        Task {
            guard loadedID != id else { return }
            _ = try? await load(id)
            scheduleUnload()
        }
    }

    func unload() {
        idleTask?.cancel()
        idleTask = nil
        loading?.task.cancel()
        loading = nil
        guard container != nil else {
            Memory.clearCache()
            return
        }
        container = nil
        loadedID = nil
        Memory.clearCache()
        NotificationCenter.default.post(name: Self.didUnload, object: nil)
    }

    private func scheduleUnload() {
        idleTask?.cancel()
        idleTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: Self.idleSeconds * 1_000_000_000)
            guard !Task.isCancelled else { return }
            self?.unload()
        }
    }

    // MARK: Loading

    private func load(_ id: String, progress: @escaping @Sendable (Double) -> Void = { _ in }) async throws -> ModelContainer {
        if loadedID == id, let container { return container }
        if let loading, loading.id == id { return try await loading.task.value }
        // Another model is in memory: let it go before the new one loads, so the two (several GB each) are never held together.
        if container != nil { unload() }
        let task = Task { try await Self.fetch(id, progress: progress) }
        loading = (id, task)
        // Only this load's own entry: a load of another model may have started meanwhile, and it must stay findable.
        defer { if loading?.task == task { loading = nil } }
        let loaded = try await task.value
        container = loaded
        loadedID = id
        return loaded
    }

    private nonisolated static func fetch(_ id: String, progress: @escaping @Sendable (Double) -> Void) async throws -> ModelContainer {
        do {
            // The files are downloaded here (see ModelDownload), so the progress follows every byte. A model already in
            // Nook's folder or the Hugging Face cache loads from there. Only when the Hub's file list cannot be read does
            // the library download it.
            let stops = ModelAdvisor.catalog.first { $0.id == id }?.family.stopTokens ?? []
            var configuration = ModelConfiguration(id: id, extraEOSTokens: stops)
            var fromOwnFolder = false
            if let local = ModelDownload.completedDirectory(for: id) {
                configuration = ModelConfiguration(directory: local, extraEOSTokens: stops)
                fromOwnFolder = local == ModelDownload.directory(for: id)
            } else if !ModelDownload.isInHubCache(id) {
                do {
                    configuration = ModelConfiguration(directory: try await ModelDownload.fetch(id, progress: progress), extraEOSTokens: stops)
                    fromOwnFolder = true
                } catch let error as ModelDownload.ListingUnavailable {
                    Log.autocomplete.error("own model download unavailable (\(error.reason, privacy: .public)), using the library")
                }
            }
            do {
                return try await #huggingFaceLoadModelContainer(
                    configuration: configuration,
                    progressHandler: { p in progress(p.fractionCompleted) }
                )
            } catch {
                // A folder marked complete that no longer loads: the next try checks every file and downloads what is wrong.
                if fromOwnFolder, !(error is CancellationError) { ModelDownload.markIncomplete(id) }
                throw error
            }
        } catch let error as URLError {
            switch error.code {
            case .notConnectedToInternet, .networkConnectionLost, .cannotFindHost, .cannotConnectToHost, .timedOut:
                throw TabwiseError(tr("autocomplete.mlx.offline"))
            default:
                throw TabwiseError(tr("autocomplete.mlx.downloadFailed", error.localizedDescription))
            }
        } catch let error as TabwiseError {
            throw error
        } catch {
            throw TabwiseError(tr("autocomplete.mlx.loadFailed", error.localizedDescription))
        }
    }
}
