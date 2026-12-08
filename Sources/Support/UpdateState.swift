import Foundation

/// What Settings and the menu show about updates. The app fills it in (`AppUpdater`, with Sparkle); this side knows
/// nothing of Sparkle, so the engine's tests build without it.
@MainActor
final class UpdateState: ObservableObject {
    static let shared = UpdateState()

    /// A downloaded release can update itself; a build from source has no feed and updates through git.
    @Published var isAvailable = false
    /// A newer version that is downloaded and waits for a quiet moment, or was found with installing by itself off:
    /// the menu offers it.
    @Published var waitingVersion: String?
    /// Checks, downloads and installs by itself.
    @Published var automaticallyUpdates = true

    var check: () -> Void = {}
    var setAutomaticallyUpdates: (Bool) -> Void = { _ in }

    var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"
    }
}
