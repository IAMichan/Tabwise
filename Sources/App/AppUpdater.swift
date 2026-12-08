import AppKit
import Sparkle

/// Updates from GitHub Releases with Sparkle. A release build carries `SUFeedURL` (the appcast the release workflow
/// publishes) and `SUPublicEDKey`; Sparkle checks the feed, shows what is new, downloads the .zip, checks its EdDSA
/// signature and that it is signed like this app, swaps the app and starts it again. A build from source has no feed,
/// so it never offers to replace itself with a release.
@MainActor
final class AppUpdater: NSObject, SPUStandardUserDriverDelegate {
    static let shared = AppUpdater()

    private var controller: SPUStandardUpdaterController?
    private let state = UpdateState.shared

    func start() {
        guard let feed = Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") as? String, !feed.isEmpty else { return }
        let controller = SPUStandardUpdaterController(startingUpdater: true, updaterDelegate: nil, userDriverDelegate: self)
        self.controller = controller
        state.isAvailable = true
        state.automaticallyChecks = controller.updater.automaticallyChecksForUpdates
        state.check = { [weak self] in self?.checkForUpdates() }
        state.setAutomaticallyChecks = { [weak self] on in
            self?.controller?.updater.automaticallyChecksForUpdates = on
            self?.state.automaticallyChecks = on
        }
    }

    /// Shows Sparkle's window: what is new, or that this is the newest version. A menu bar app is not in front, so it
    /// comes forward first.
    func checkForUpdates() {
        guard let controller else { return }
        NSApp.activate()
        controller.checkForUpdates(nil)
    }

    // MARK: SPUStandardUserDriverDelegate

    // Tabwise lives in the menu bar: an update found in the background does not pop up over what you are writing.
    // The menu offers it instead, until you open it.
    nonisolated var supportsGentleScheduledUpdateReminders: Bool { true }

    nonisolated func standardUserDriverShouldHandleShowingScheduledUpdate(_ update: SUAppcastItem,
                                                                          andInImmediateFocus immediateFocus: Bool) -> Bool {
        immediateFocus
    }

    nonisolated func standardUserDriverWillHandleShowingUpdate(_ handleShowingUpdate: Bool, forUpdate update: SUAppcastItem,
                                                               state: SPUUserUpdateState) {
        let version = update.displayVersionString
        Task { @MainActor in
            if !handleShowingUpdate { UpdateState.shared.waitingVersion = version }
        }
    }

    nonisolated func standardUserDriverDidReceiveUserAttention(forUpdate update: SUAppcastItem) {
        Task { @MainActor in UpdateState.shared.waitingVersion = nil }
    }

    nonisolated func standardUserDriverWillFinishUpdateSession() {
        Task { @MainActor in UpdateState.shared.waitingVersion = nil }
    }
}
