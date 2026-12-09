import AppKit
import SwiftUI

/// The one window: a sidebar with the pages (general, apps, style & context, playground, statistics) and the page.
struct SettingsWindow: View {
    @ObservedObject private var navigation = SettingsNavigation.shared
    @ObservedObject private var i18n = I18n.shared

    var body: some View {
        NavigationSplitView {
            List(AutocompleteSettingsTab.allCases, selection: Binding(get: { navigation.page }, set: { if let page = $0 { navigation.page = page } })) { page in
                Label { Text(page.title) } icon: { SettingsIconTile(symbol: page.symbol, size: 22) }
                    .tag(page)
            }
            .navigationSplitViewColumnWidth(min: 170, ideal: 190, max: 240)
            .safeAreaInset(edge: .bottom, spacing: 0) { SidebarFooter() }
        } detail: {
            Form {
                Section { PageHeader(page: navigation.page) }
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets())
                AutocompleteSettingsSection(page: navigation.page)
            }
            .formStyle(.grouped)
            .navigationTitle(navigation.page.title)
            .id(navigation.page)
        }
        .frame(minWidth: 720, minHeight: 520)
        .tint(TabwiseTheme.Brand.accent)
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

/// A page's symbol on a tile, as System Settings draws its panes: cream on ink like Tabwise's icon, the same quiet tile
/// for every page.
struct SettingsIconTile: View {
    let symbol: String
    let size: CGFloat

    var body: some View {
        RoundedRectangle(cornerRadius: size * 0.26, style: .continuous)
            .fill(LinearGradient(colors: [TabwiseTheme.Brand.tileTop, TabwiseTheme.Brand.tileBottom], startPoint: .top, endPoint: .bottom))
            .overlay(
                RoundedRectangle(cornerRadius: size * 0.26, style: .continuous)
                    .strokeBorder(Color.white.opacity(0.12), lineWidth: 0.5)
            )
            .overlay(
                Image(systemName: symbol)
                    .font(.system(size: size * 0.5, weight: .semibold))
                    .foregroundStyle(TabwiseTheme.Brand.cream)
            )
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// The top of a page: its tile, its title and one line on what it is for.
private struct PageHeader: View {
    let page: AutocompleteSettingsTab

    var body: some View {
        HStack(spacing: TabwiseTheme.Spacing.lg) {
            SettingsIconTile(symbol: page.symbol, size: 44)
            VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xxs) {
                Text(page.title).font(.title2.weight(.semibold))
                Text(page.lead)
                    .font(TabwiseTheme.TextStyle.detail)
                    .foregroundStyle(TabwiseTheme.textSecondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, TabwiseTheme.Spacing.xs)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}
