import AppKit
import Combine
import Foundation
import IOKit.ps

/// What the Mac says about its power right now, as `CompletionPower` reads it. A test fills it in by hand.
struct EnergySignals: Equatable {
    /// macOS Low Power Mode is on.
    var lowPowerMode = false
    /// The thermal state is serious or critical.
    var hot = false
    /// Running on the battery.
    var onBattery = false

    /// Every reading at once.
    static func current() -> EnergySignals {
        let thermal = ProcessInfo.processInfo.thermalState
        return EnergySignals(lowPowerMode: ProcessInfo.processInfo.isLowPowerModeEnabled,
                             hot: thermal == .serious || thermal == .critical,
                             onBattery: isOnBattery)
    }

    /// Running on the battery (false on a desktop Mac and on a MacBook on the charger).
    static var isOnBattery: Bool {
        guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let type = IOPSGetProvidingPowerSourceType(info)?.takeUnretainedValue() else { return false }
        return (type as String) == kIOPMBatteryPowerKey
    }
}

/// Keeps the Mac's power signals for autocomplete: updated the moment macOS announces a change (the charger,
/// Low Power Mode, the thermal state, or waking from sleep). Only a changed reading is published.
@MainActor
final class EnergyMonitor: ObservableObject {
    static let shared = EnergyMonitor()

    @Published private(set) var signals = EnergySignals.current()

    private var started = false
    private var observers: [NSObjectProtocol] = []
    private var workspaceObservers: [NSObjectProtocol] = []
    private var powerSource: CFRunLoopSource?

    private init() {}

    /// Starts following the Mac. Safe to call more than once.
    func start() {
        guard !started else { return }
        started = true
        for name in [Notification.Name.NSProcessInfoPowerStateDidChange, ProcessInfo.thermalStateDidChangeNotification] {
            observers.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in
                Task { @MainActor in EnergyMonitor.shared.refresh() }
            })
        }
        workspaceObservers.append(NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in
            Task { @MainActor in EnergyMonitor.shared.refresh() }
        })
        if let source = IOPSNotificationCreateRunLoopSource({ _ in
            Task { @MainActor in EnergyMonitor.shared.refresh() }
        }, nil)?.takeRetainedValue() {
            CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
            powerSource = source
        }
        refresh()
    }

    func refresh() {
        let now = EnergySignals.current()
        if now != signals { signals = now }
    }
}
