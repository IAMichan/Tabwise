import AppKit
import SwiftUI

/// The one window: a sidebar with the pages (general, apps, style & context, playground, statistics) and the page.
struct SettingsWindow: View {
    @ObservedObject private var navigation = SettingsNavigation.shared
    @ObservedObject private var i18n = I18n.shared

    var body: some View {
        NavigationSplitView {
            SettingsSidebar(selection: $navigation.page)
                .navigationSplitViewColumnWidth(min: 180, ideal: 200, max: 240)
        } detail: {
            Form {
                AutocompleteSettingsSection(page: navigation.page)
            }
            .formStyle(.grouped)
            .toggleStyle(.tabwiseSwitch)
            .tint(TabwiseTheme.controlTint)
            .navigationTitle(navigation.page.title)
            .id(navigation.page)
        }
        .frame(minWidth: 720, minHeight: 520)
        .id(i18n.language)
    }

    private static var window: NSWindow?
    private static var closeObserver: NSObjectProtocol?

    /// Shows the window and brings the app forward (a menu bar app has no Dock icon to click).
    /// When closed, the window and its SwiftUI view hierarchy are released so background permission/UI timers and
    /// SwiftUI observations do not stay active in a menu bar app.
    @MainActor
    static func open() {
        if window == nil {
            let made = NSWindow(contentViewController: NSHostingController(rootView: SettingsWindow()))
            made.title = SettingsNavigation.shared.page.title
            made.styleMask = [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView]
            made.setContentSize(NSSize(width: 820, height: 640))
            made.isReleasedWhenClosed = false
            made.setFrameAutosaveName("Settings")
            if !made.setFrameUsingName("Settings") {
                made.center()
            }
            window = made
            closeObserver = NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: made, queue: .main) { _ in
                Task { @MainActor in
                    SettingsWindow.teardown()
                }
            }
        }
        NSApp.activate()
        window?.makeKeyAndOrderFront(nil)
    }

    @MainActor
    private static func teardown() {
        if let observer = closeObserver {
            NotificationCenter.default.removeObserver(observer)
            closeObserver = nil
        }
        window?.contentViewController = nil
        window = nil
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

/// The pages, as System Settings lists them: the page's symbol in the secondary color, the chosen page on a quiet fill.
private struct SettingsSidebar: View {
    @Binding var selection: AutocompleteSettingsTab

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: TabwiseTheme.Spacing.xxs) {
                    ForEach(AutocompleteSettingsTab.allCases) { page in
                        SidebarRow(page: page, selected: page == selection) { selection = page }
                    }
                }
                .padding(.horizontal, TabwiseTheme.Spacing.md)
                .padding(.top, TabwiseTheme.Spacing.sm)
            }
            SidebarFooter()
        }
    }
}

/// One page in the sidebar.
private struct SidebarRow: View {
    let page: AutocompleteSettingsTab
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 9) {
                Image(icon: page.symbol)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(selected ? TabwiseTheme.textStrong : TabwiseTheme.textSecondary)
                    .frame(width: 20)
                    .accessibilityHidden(true)
                Text(page.title)
                    .fontWeight(selected ? .medium : .regular)
                    .foregroundStyle(TabwiseTheme.textStrong)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 8)
            .frame(height: 30)
            .contentShape(Rectangle())
            .roundedBackground(selected ? TabwiseTheme.selection : hovering ? TabwiseTheme.smoke.opacity(0.6) : .clear,
                               radius: TabwiseTheme.Radius.control)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .accessibilityAddTraits(selected ? [.isSelected] : [])
    }
}
