import AppKit
import SwiftUI

/// The app's colors, type, radii and spacing, in one place. Built on the system's own colors so the app follows the
/// Mac's light or dark appearance and accent color.
enum TabwiseTheme {
    // MARK: Colors

    /// Primary text.
    static let paper = Color.primary
    static let textStrong = Color.primary
    static let textSecondary = Color.secondary
    static let textTertiary = Color(nsColor: .tertiaryLabelColor)
    static let mint = Color(nsColor: .systemGreen)
    static let amber = Color(nsColor: .systemOrange)
    static let coral = Color(nsColor: .systemRed)
    /// A recessed background, for a text box or a code block.
    static let well = Color(nsColor: .textBackgroundColor).opacity(0.6)
    /// A faint fill, behind a tag.
    static let smoke = Color.primary.opacity(0.07)
    /// The tint of buttons, menus and pickers on the Settings pages: the text color, so they read as quiet controls and
    /// not in the accent (which macOS would otherwise give every button on a form).
    static let controlTint = Color.primary
    /// The fill of the selected page in the sidebar.
    static let selection = Color.primary.opacity(0.09)

    /// The colors of Tabwise's icon (scripts/make-icon.py): ink and cream, with a coral Tab stop. Each follows the
    /// Mac's light or dark appearance, as the icon does.
    enum Brand {
        /// The Tab stop's coral: the app's accent, for prominent buttons, switches and charts. The same as the asset
        /// catalog's AccentColor.
        static let accent = dynamic(light: 0xF0532F, dark: 0xFF6A47)
        /// The ground of a tile: ink in light, a warm ink a step up from the window in dark.
        static let tileTop = dynamic(light: 0x34312D, dark: 0x4A4641)
        static let tileBottom = dynamic(light: 0x141414, dark: 0x2E2B28)
        /// The mark on a tile: cream.
        static let cream = Color(nsColor: rgb(0xF5F1E8))

        private static func dynamic(light: UInt32, dark: UInt32) -> Color {
            Color(nsColor: NSColor(name: nil) { appearance in
                appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? rgb(dark) : rgb(light)
            })
        }

        private static func rgb(_ hex: UInt32) -> NSColor {
            NSColor(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                    blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
        }
    }

    // MARK: Type

    static func font(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font { .system(size: size, weight: weight) }
    static func mono(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight, design: .monospaced)
    }

    enum TextStyle {
        static let body = Font.body
        static let detail = Font.callout
        static let label = Font.callout.weight(.medium)
        static let caption = Font.caption
    }

    // MARK: Layout

    enum Spacing {
        static let xxs: CGFloat = 2
        static let xs: CGFloat = 4
        static let sm: CGFloat = 6
        static let md: CGFloat = 10
        static let lg: CGFloat = 14
    }

    enum Radius {
        static let chip: CGFloat = 5
        static let control: CGFloat = 7
        static let card: CGFloat = 10
    }
}

extension Image {
    /// An SF Symbol by name.
    init(icon symbol: String) { self.init(systemName: symbol) }
}

extension Label where Title == Text, Icon == Image {
    init(_ title: String, icon symbol: String) { self.init(title, systemImage: symbol) }
}

extension View {
    /// A filled rounded rectangle behind the view.
    func roundedBackground(_ fill: some ShapeStyle, radius: CGFloat) -> some View {
        background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(fill))
    }

    /// A rounded border drawn inside the view's edge.
    func roundedStrokeBorder<Stroke: ShapeStyle>(_ stroke: Stroke, radius: CGFloat, lineWidth: CGFloat = 1) -> some View {
        overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(stroke, lineWidth: lineWidth))
    }

    /// A text field on a Settings row.
    func settingsField() -> some View { textFieldStyle(.roundedBorder) }

    /// A row that belongs to the switch above it: indented under it.
    func settingsDependent() -> some View { padding(.leading, TabwiseTheme.Spacing.lg) }

    /// A small switch, for a toggle in a list row.
    func compactSwitch() -> some View { toggleStyle(.tabwiseSwitch).controlSize(.mini) }
}

/// A switch in Tabwise's coral. The Settings pages tint everything else neutral (`TabwiseTheme.controlTint`), so the
/// accent marks only what is on, not every button and menu.
struct TabwiseSwitchStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Toggle(configuration).toggleStyle(.switch).tint(TabwiseTheme.Brand.accent)
    }
}

extension ToggleStyle where Self == TabwiseSwitchStyle {
    static var tabwiseSwitch: TabwiseSwitchStyle { TabwiseSwitchStyle() }
}

extension PrimitiveButtonStyle where Self == BorderedProminentButtonStyle {
    static var tabwiseProminent: BorderedProminentButtonStyle { .borderedProminent }
}

extension PrimitiveButtonStyle where Self == BorderlessButtonStyle {
    static var tabwiseBorderless: BorderlessButtonStyle { .borderless }
}

extension TimelineSchedule where Self == PeriodicTimelineSchedule {
    /// A redraw every `interval` seconds, for a status that is looked at again while it is on screen.
    static func tabwiseTicks(every interval: TimeInterval) -> PeriodicTimelineSchedule {
        .periodic(from: .now, by: interval)
    }
}
