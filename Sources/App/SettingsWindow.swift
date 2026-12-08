import AppKit
import SwiftUI

/// The one window: a sidebar with the pages (general, apps, style & context, playground, statistics) and the page.
struct SettingsWindow: View {
    @ObservedObject private var navigation = SettingsNavigation.shared
    @ObservedObject private var i18n = I18n.shared

    var body: some View {
        NavigationSplitView {
            List(AutocompleteSettingsTab.allCases, selection: Binding(get: { navigation.page }, set: { if let page = $0 { navigation.page = page } })) { page in
                Label(page.title, systemImage: page.symbol).tag(page)
            }
            .navigationSplitViewColumnWidth(min: 170, ideal: 190, max: 240)
            .safeAreaInset(edge: .bottom, spacing: 0) { SidebarFooter() }
        } detail: {
            Form {
                AutocompleteSettingsSection(page: navigation.page)
            }
            .formStyle(.grouped)
            .navigationTitle(navigation.page.title)
            .id(navigation.page)
        }
        .frame(minWidth: 720, minHeight: 520)
        .id(i18n.language)
    }

    private static var window: NSWindow?

    /// Shows the window and brings the app forward (a menu bar app has no Dock icon to click).
    @MainActor
    static func open() {
        if window == nil {
            let made = NSWindow(contentViewController: NSHostingController(rootView: SettingsWindow()))
            made.title = SettingsNavigation.shared.page.title
            made.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
            made.setContentSize(NSSize(width: 820, height: 640))
            made.isReleasedWhenClosed = false
            made.setFrameAutosaveName("Settings")
            made.center()
            window = made
        }
        NSApp.activate()
        window?.makeKeyAndOrderFront(nil)
    }
}

/// The app's name, icon and version at the foot of the sidebar.
private struct SidebarFooter: View {
    var body: some View {
        HStack(spacing: TabwiseTheme.Spacing.md) {
            Image(nsImage: NSApp.applicationIconImage)
                .resizable()
                .frame(width: 28, height: 28)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 0) {
                Text("Tabwise").font(TabwiseTheme.TextStyle.label.weight(.semibold))
                Text(UpdateState.shared.version)
                    .font(TabwiseTheme.TextStyle.caption)
                    .foregroundStyle(TabwiseTheme.textSecondary)
                    .monospacedDigit()
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, TabwiseTheme.Spacing.lg)
        .padding(.vertical, TabwiseTheme.Spacing.md)
        .accessibilityElement(children: .combine)
    }
}
