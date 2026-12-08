import AppKit
import Sparkle

/// Updates from GitHub Releases with Sparkle. A release build carries `SUFeedURL` (the appcast the release workflow
/// publishes) and `SUPublicEDKey`. Sparkle checks the feed every six hours, downloads a newer .zip in the background and
/// checks its EdDSA signature and that it is signed like this app. Tabwise then installs it by itself at a quiet
/// moment, after two minutes without a key or mouse event, and starts again: nobody has to click anything. With
/// "Install updates automatically" off, a newer version waits in the menu bar menu instead. A build from source has no
/// feed, so it never replaces itself with a release.
@MainActor
final class AppUpdater: NSObject, SPUUpdaterDelegate, SPUStandardUserDriverDelegate {
    static let shared = AppUpdater()

    /// How long the Mac has to be left alone before a downloaded update installs and Tabwise restarts.
    private static let quietSeconds: TimeInterval = 120

    private var controller: SPUStandardUpdaterController?
    private let state = UpdateState.shared
    /// Sparkle's "install now" for an update it downloaded, until the quiet moment comes.
    private var installNow: (() -> Void)?
    private var quietTimer: Timer?

    func start() {
        guard let feed = Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") as? String, !feed.isEmpty else { return }
        let controller = SPUStandardUpdaterController(startingUpdater: true, updaterDelegate: self, userDriverDelegate: self)
        self.controller = controller
        let updater = controller.updater
        state.isAvailable = true
        state.automaticallyUpdates = updater.automaticallyChecksForUpdates && updater.automaticallyDownloadsUpdates
        state.check = { [weak self] in self?.checkForUpdates() }
        state.setAutomaticallyUpdates = { [weak self] on in
            guard let updater = self?.controller?.updater else { return }
            // Installing by itself needs checking by itself: one switch for both.
            updater.automaticallyChecksForUpdates = on
            updater.automaticallyDownloadsUpdates = on
            self?.state.automaticallyUpdates = on
        }
    }

    /// The menu's "Update to …" installs a downloaded update right away; otherwise Sparkle's window shows what is new,
    /// or that this is the newest version. A menu bar app is not in front, so it comes forward first.
    func checkForUpdates() {
        if let installNow {
            self.installNow = nil
            installNow()
            return
        }
        guard let controller else { return }
        NSApp.activate()
        controller.checkForUpdates(nil)
    }

    /// Installs once nobody has touched the Mac for a while, so the restart never lands in the middle of a sentence.
    private func installWhenQuiet(_ install: @escaping () -> Void, version: String) {
        installNow = install
        state.waitingVersion = version
        quietTimer?.invalidate()
        quietTimer = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { _ in
            MainActor.assumeIsolated { AppUpdater.shared.installIfQuiet() }
        }
    }

    private func installIfQuiet() {
        guard let installNow else { quietTimer?.invalidate(); quietTimer = nil; return }
        let anyInput = CGEventType(rawValue: ~0)!
        guard CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: anyInput) >= Self.quietSeconds else { return }
        quietTimer?.invalidate()
        quietTimer = nil
        self.installNow = nil
        installNow()
    }

    // MARK: SPUUpdaterDelegate

    /// A downloaded update would otherwise wait until Tabwise quits, which a menu bar app hardly ever does.
    nonisolated func updater(_ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem,
                             immediateInstallationBlock: @escaping () -> Void) -> Bool {
        let version = item.displayVersionString
        // Sparkle calls its delegate on the main thread.
        MainActor.assumeIsolated { AppUpdater.shared.installWhenQuiet(immediateInstallationBlock, version: version) }
        return true
    }

    // MARK: SPUStandardUserDriverDelegate

    // Tabwise lives in the menu bar: an update found in the background does not pop up over what you are writing.
    // With installing by itself off, the menu offers it instead, until you open it.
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
        Task { @MainActor in
            if AppUpdater.shared.installNow == nil { UpdateState.shared.waitingVersion = nil }
        }
    }

    nonisolated func standardUserDriverWillFinishUpdateSession() {
        Task { @MainActor in
            if AppUpdater.shared.installNow == nil { UpdateState.shared.waitingVersion = nil }
        }
    }
}
