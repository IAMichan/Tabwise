import AppKit
import ApplicationServices
import ScreenCaptureKit

/// Whether the app may read the screen without the user asking. `CGPreflightScreenCaptureAccess` can say yes while
/// ScreenCaptureKit still says no (after a rebuild with another signature); the first such refusal stops automatic reads
/// until the app restarts.
@MainActor
enum ScreenAccess {
    /// Only written on the main actor; a stale read from elsewhere only delays the stop by one check.
    nonisolated(unsafe) private(set) static var refused = false

    /// True when an automatic read may call ScreenCaptureKit.
    nonisolated static var isUsable: Bool { !refused && CGPreflightScreenCaptureAccess() }

    /// Called with the error of a failed capture: a refusal turns automatic reads off for this launch.
    static func note(_ error: Error) {
        let error = error as NSError
        if error.domain == SCStreamErrorDomain, error.code == SCStreamError.Code.userDeclined.rawValue { refused = true }
    }
}

/// The macOS privacy permissions autocomplete uses: whether each is granted and where it lives in System Settings ›
/// Privacy & Security.
enum SystemPermission: String, CaseIterable, Identifiable {
    case screen, accessibility, inputMonitoring

    var id: String { rawValue }

    /// Asks macOS without showing anything.
    var isGranted: Bool {
        switch self {
        case .screen: return ScreenAccess.isUsable
        case .accessibility: return AXIsProcessTrusted()
        case .inputMonitoring: return CGPreflightListenEventAccess()
        }
    }

    private var settingsAnchor: String {
        switch self {
        case .screen: return "Privacy_ScreenCapture"
        case .accessibility: return "Privacy_Accessibility"
        case .inputMonitoring: return "Privacy_ListenEvent"
        }
    }

    @MainActor
    func openSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?\(settingsAnchor)") {
            NSWorkspace.shared.open(url)
        }
    }
}

/// Follows the permissions while Settings is open (once a second) and when the app comes forward, and tells autocomplete
/// the moment Accessibility or Input Monitoring changes.
@MainActor
final class PermissionMonitor: ObservableObject {
    static let shared = PermissionMonitor()

    @Published private(set) var granted: [SystemPermission: Bool]

    private var watchers = 0
    private var timer: Timer?
    private var activeObserver: NSObjectProtocol?

    private init() {
        granted = Self.check()
        activeObserver = NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil,
                                                                queue: .main) { _ in
            MainActor.assumeIsolated { PermissionMonitor.shared.refresh() }
        }
    }

    func isGranted(_ permission: SystemPermission) -> Bool { granted[permission] ?? false }

    func refresh() {
        let now = Self.check()
        let trusted = now[.accessibility] ?? false
        let keysChanged = [SystemPermission.accessibility, .inputMonitoring].contains { now[$0] != granted[$0] }
        if now != granted { granted = now }
        if keysChanged || AutocompleteController.shared.trusted != trusted { AutocompleteController.shared.refresh() }
    }

    func watch() {
        watchers += 1
        refresh()
        guard timer == nil else { return }
        timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
            MainActor.assumeIsolated { PermissionMonitor.shared.refresh() }
        }
    }

    func unwatch() {
        watchers = max(0, watchers - 1)
        guard watchers == 0 else { return }
        timer?.invalidate()
        timer = nil
    }

    private static func check() -> [SystemPermission: Bool] {
        Dictionary(uniqueKeysWithValues: SystemPermission.allCases.map { ($0, $0.isGranted) })
    }
}
