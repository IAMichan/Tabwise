import AppKit
import Combine
import SwiftUI

/// Starts autocomplete, keeps the menu bar icon (with the words taken today, when turned on) and its menu.
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private var statusItem: NSStatusItem?
    private var countWatch: AnyCancellable?

    func applicationDidFinishLaunching(_ notification: Notification) {
        // `Tabwise --evaluate`: measure the suggestions and quit, nothing else (see `EvaluationCommand`).
        if EvaluationCommand.requested { return EvaluationCommand.run() }
        EnergyMonitor.shared.start()
        AppUpdater.shared.start()
        makeStatusItem()
        watchCount()
        AutocompleteController.shared.refresh()
        // First launch, or autocomplete still off: show Settings, so the one switch that matters is right there.
        if !AutocompleteStore.shared.prefs.enabled { openSettings() }
    }

    func applicationWillTerminate(_ notification: Notification) {
        AutocompleteController.shared.flush()
    }

    /// Opening the app again (from Finder or Spotlight) while it runs shows Settings: there is no other window.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        openSettings()
        return false
    }

    // MARK: Menu bar

    /// The icon's mark in the menu bar: two faint dots (the suggestion still to come), the Tab arrow and its stop (→|),
    /// on the grid of scripts/make-icon.py. A template, so macOS draws it in the menu bar's own color, light or dark;
    /// the dots keep their faintness as transparency.
    private static func menuBarImage() -> NSImage {
        let image = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
            let mid: CGFloat = 9
            NSColor.black.withAlphaComponent(0.35).setFill()
            for x: CGFloat in [2, 5] {
                NSBezierPath(ovalIn: NSRect(x: x - 1, y: mid - 1, width: 2, height: 2)).fill()
            }
            let arrow = NSBezierPath()
            arrow.move(to: NSPoint(x: 8, y: mid))
            arrow.line(to: NSPoint(x: 12.75, y: mid))
            arrow.move(to: NSPoint(x: 9.9, y: mid + 3.1))
            arrow.line(to: NSPoint(x: 13, y: mid))
            arrow.line(to: NSPoint(x: 9.9, y: mid - 3.1))
            arrow.move(to: NSPoint(x: 16, y: mid + 3.7))
            arrow.line(to: NSPoint(x: 16, y: mid - 3.7))
            arrow.lineWidth = 2
            arrow.lineCapStyle = .round
            arrow.lineJoinStyle = .round
            NSColor.black.setStroke()
            arrow.stroke()
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = tr("app.name")
        return image
    }

    private func makeStatusItem() {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        if let button = item.button {
            button.image = Self.menuBarImage()
        }
        let menu = NSMenu()
        menu.delegate = self
        item.menu = menu
        statusItem = item
    }

    /// The menu is built each time it opens, so it always says what is true now.
    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        let store = AutocompleteStore.shared
        let autocomplete = AutocompleteController.shared
        let status = NSMenuItem(title: statusText, action: nil, keyEquivalent: "")
        status.isEnabled = false
        menu.addItem(status)
        menu.addItem(.separator())
        let toggle = NSMenuItem(title: store.prefs.enabled ? tr("app.menu.turnOff") : tr("app.menu.turnOn"),
                                action: #selector(toggleEnabled), keyEquivalent: "")
        toggle.target = self
        menu.addItem(toggle)
        if store.prefs.enabled {
            let pause = NSMenuItem(title: autocomplete.isPausedEverywhere ? tr("autocomplete.menu.resume") : tr("autocomplete.menu.pause"),
                                   action: #selector(togglePause), keyEquivalent: "")
            pause.target = self
            menu.addItem(pause)
        }
        menu.addItem(.separator())
        let settings = NSMenuItem(title: tr("app.menu.settings"), action: #selector(openSettingsFromMenu), keyEquivalent: ",")
        settings.target = self
        menu.addItem(settings)
        let updates = UpdateState.shared
        if updates.isAvailable {
            let title = updates.waitingVersion.map { tr("app.menu.updateWaiting", $0) } ?? tr("app.menu.checkUpdates")
            let check = NSMenuItem(title: title, action: #selector(checkForUpdates), keyEquivalent: "")
            check.target = self
            menu.addItem(check)
        }
        menu.addItem(.separator())
        menu.addItem(NSMenuItem(title: tr("app.menu.quit"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))
    }

    private var statusText: String {
        let autocomplete = AutocompleteController.shared
        guard AutocompleteStore.shared.prefs.enabled else { return tr("autocomplete.offTitle") }
        switch autocomplete.state {
        case .off: return tr("autocomplete.offTitle")
        case .noAccess: return tr("autocomplete.access")
        case .noModel: return tr("autocomplete.noModel")
        case .failed: return tr("autocomplete.failed")
        case .loading: return tr("autocomplete.loading")
        case .ready: return autocomplete.isPausedEverywhere ? tr("autocomplete.paused") : tr("autocomplete.ready")
        }
    }

    @objc private func toggleEnabled() {
        AutocompleteStore.shared.prefs.enabled.toggle()
        AutocompleteController.shared.refresh()
        if AutocompleteStore.shared.prefs.enabled, !AutocompleteController.shared.trusted {
            AutocompleteController.shared.askForAccessibility()
        }
    }

    @objc private func togglePause() { AutocompleteController.shared.togglePauseEverywhere() }

    @objc private func openSettingsFromMenu() { openSettings() }

    @objc private func checkForUpdates() { AppUpdater.shared.checkForUpdates() }

    private func openSettings() {
        SettingsWindow.open()
    }

    /// The words autocomplete typed today, next to the icon, when turned on in Settings. Follows every taken word, and
    /// starts again at zero when the day changes.
    private func watchCount() {
        let store = AutocompleteStore.shared
        let dayChanged = NotificationCenter.default.publisher(for: .NSCalendarDayChanged).map { _ in () }.prepend(())
        countWatch = store.$stats.combineLatest(store.$prefs, dayChanged)
            .map { stats, prefs, _ -> Int? in prefs.enabled && prefs.menuBarCount ? stats.day().words : nil }
            .removeDuplicates()
            .receive(on: RunLoop.main)
            .sink { [weak self] words in
                MainActor.assumeIsolated { self?.showCount(words) }
            }
    }

    private func showCount(_ words: Int?) {
        guard let item = statusItem, let button = item.button else { return }
        if let words {
            item.length = NSStatusItem.variableLength
            button.font = .monospacedDigitSystemFont(ofSize: NSFont.menuBarFont(ofSize: 0).pointSize, weight: .regular)
            button.title = words.formatted()
            button.imagePosition = .imageLeading
            button.toolTip = tr("autocomplete.menuBarCount.tooltip", words)
        } else {
            item.length = NSStatusItem.squareLength
            button.title = ""
            button.imagePosition = .imageOnly
            button.toolTip = nil
        }
    }
}
