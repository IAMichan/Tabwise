import AppKit
import SwiftUI

/// Nook Autocomplete: suggestions as you type in any Mac app, from a model on this Mac. A menu bar app: the icon's menu
/// turns it on or off, pauses it, and opens Settings (see `AppDelegate`).
@main
struct NookAutocompleteApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    var body: some Scene {
        // The Settings window is AppKit's (`SettingsWindow.open`), so the menu bar menu can open it; no scene of its own.
        Settings { EmptyView() }
    }
}
