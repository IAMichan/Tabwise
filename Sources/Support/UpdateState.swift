import Foundation

/// What Settings and the menu show about updates. The app fills it in (`AppUpdater`, with Sparkle); this side knows
/// nothing of Sparkle, so the engine's tests build without it.
@MainActor
final class UpdateState: ObservableObject {
    static let shared = UpdateState()

    /// A downloaded release can update itself; a build from source has no feed and updates through git.
    @Published var isAvailable = false
    /// A newer version that was found while Tabwise was in the background: the menu offers it.
    @Published var waitingVersion: String?
    @Published var automaticallyChecks = true

    var check: () -> Void = {}
    var setAutomaticallyChecks: (Bool) -> Void = { _ in }

    var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"
    }
}
