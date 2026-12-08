import SwiftUI

// The building blocks of the Settings pages: one look for every row, note and section title.

/// How a status row is doing.
enum StatusState {
    case done, todo, warning, error

    var symbol: String {
        switch self {
        case .done: return "checkmark.circle.fill"
        case .todo: return "circle"
        case .warning: return "exclamationmark.circle.fill"
        case .error: return "xmark.circle.fill"
        }
    }

    var color: Color {
        switch self {
        case .done: return NookTheme.mint
        case .todo: return NookTheme.textTertiary
        case .warning: return NookTheme.amber
        case .error: return NookTheme.coral
        }
    }
}

/// A status with an icon, a title, a detail and buttons at the end.
struct StatusRow<Trailing: View>: View {
    let title: String
    let detail: String
    let state: StatusState
    @ViewBuilder var trailing: () -> Trailing

    var body: some View {
        HStack(spacing: NookTheme.Spacing.lg) {
            Image(icon: state.symbol)
                .font(NookTheme.font(17))
                .foregroundStyle(state.color)
                .frame(width: 22)
            VStack(alignment: .leading, spacing: NookTheme.Spacing.xxs) {
                Text(title)
                if !detail.isEmpty {
                    Text(detail)
                        .font(NookTheme.TextStyle.detail)
                        .foregroundStyle(state == .warning || state == .error ? state.color : NookTheme.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: NookTheme.Spacing.md)
            trailing().controlSize(.small)
        }
        .padding(.vertical, NookTheme.Spacing.xxs)
    }
}

/// A title with its explanation under it.
struct SettingRowText: View {
    let title: String
    let detail: String

    var body: some View {
        VStack(alignment: .leading, spacing: NookTheme.Spacing.xxs) {
            Text(title).foregroundStyle(NookTheme.paper)
            if !detail.isEmpty { SettingsExplanation(text: detail) }
        }
    }
}

/// An explanation in secondary text.
struct SettingsExplanation: View {
    let text: String

    var body: some View {
        Text(text)
            .font(NookTheme.TextStyle.detail)
            .foregroundStyle(NookTheme.textSecondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// A switch with a title and an explanation.
struct SettingToggle: View {
    let title: String
    let detail: String
    @Binding var isOn: Bool

    init(_ title: String, detail: String, isOn: Binding<Bool>) {
        self.title = title
        self.detail = detail
        self._isOn = isOn
    }

    var body: some View {
        Toggle(isOn: $isOn) { SettingRowText(title: title, detail: detail) }
    }
}

/// A row's label: a title with an explanation.
struct SettingLabel: View {
    let title: String
    let detail: String

    init(_ title: String, detail: String) {
        self.title = title
        self.detail = detail
    }

    var body: some View { SettingRowText(title: title, detail: detail) }
}

/// A translated row title.
struct SettingText: View {
    let key: String

    init(_ key: String) { self.key = key }

    var body: some View { Text(tr(key)) }
}

/// A section's title, with what it is about under it.
struct SettingsSectionTitle: View {
    let title: String
    var info: String?

    init(_ title: String, info: String? = nil) {
        self.title = title
        self.info = info
    }

    var body: some View {
        VStack(alignment: .leading, spacing: NookTheme.Spacing.xxs) {
            Text(title)
            if let info, !info.isEmpty { SettingsExplanation(text: info) }
        }
    }
}

/// An ⓘ that shows a longer explanation in a popover.
struct SettingsInfoButton: View {
    let text: String
    var tint: Color = NookTheme.textTertiary
    @State private var shown = false

    var body: some View {
        Button { shown.toggle() } label: {
            Image(icon: "info.circle")
                .font(NookTheme.TextStyle.detail)
                .foregroundStyle(tint)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(text)
        .accessibilityLabel(tr("settings.info.more"))
        .accessibilityHint(text)
        .popover(isPresented: $shown, arrowEdge: .bottom) {
            Text(text)
                .font(NookTheme.TextStyle.body)
                .foregroundStyle(NookTheme.textStrong)
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: 300, alignment: .leading)
                .padding(NookTheme.Spacing.lg)
        }
    }
}

/// A label with an ⓘ next to it.
struct SettingInfoLabel: View {
    let title: String
    let info: String

    init(_ title: String, info: String) {
        self.title = title
        self.info = info
    }

    var body: some View {
        HStack(spacing: NookTheme.Spacing.xs) {
            Text(title)
            if !info.isEmpty { SettingsInfoButton(text: info) }
        }
    }
}

/// A short note under a setting.
struct SettingNote: View {
    enum Tone { case info, success, warning, error }

    let text: String
    var tone: Tone = .info

    init<S: StringProtocol>(_ text: S, tone: Tone = .info) {
        self.text = String(text)
        self.tone = tone
    }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: NookTheme.Spacing.xs) {
            if let symbol { Image(icon: symbol).accessibilityHidden(true) }
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .font(NookTheme.TextStyle.detail)
        .foregroundStyle(color)
    }

    private var symbol: String? {
        switch tone {
        case .info: return nil
        case .success: return "checkmark.circle.fill"
        case .warning: return "exclamationmark.triangle.fill"
        case .error: return "xmark.octagon.fill"
        }
    }

    private var color: Color {
        switch tone {
        case .info: return NookTheme.textSecondary
        case .success: return NookTheme.mint
        case .warning: return NookTheme.amber
        case .error: return NookTheme.coral
        }
    }
}

/// "In use", next to the model that runs now.
struct InUseLabel: View {
    let title: String

    init(_ title: String) { self.title = title }

    var body: some View {
        Label(title, icon: "checkmark.circle.fill")
            .font(NookTheme.TextStyle.label)
            .foregroundStyle(NookTheme.mint)
            .lineLimit(1)
            .fixedSize()
    }
}

/// A small tag.
struct NookTag: View {
    enum Size { case small, regular }

    let text: String
    var tint: Color?
    var size: Size = .small

    init(_ text: String, tint: Color? = nil, size: Size = .small) {
        self.text = text
        self.tint = tint
        self.size = size
    }

    var body: some View {
        Text(text)
            .font(size == .small ? NookTheme.TextStyle.caption : NookTheme.TextStyle.label)
            .foregroundStyle(tint ?? NookTheme.textSecondary)
            .lineLimit(1)
            .padding(.horizontal, size == .small ? NookTheme.Spacing.xs : NookTheme.Spacing.sm)
            .padding(.vertical, size == .small ? 1 : NookTheme.Spacing.xxs)
            .roundedBackground(tint.map { $0.opacity(0.14) } ?? NookTheme.smoke, radius: NookTheme.Radius.chip)
            .fixedSize()
    }
}

/// A spinner with what is going on.
struct BusyLine: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        HStack(spacing: NookTheme.Spacing.sm) {
            ProgressView().controlSize(.small)
            Text(text).font(NookTheme.TextStyle.detail).foregroundStyle(NookTheme.textSecondary)
        }
    }
}

/// A search box.
struct NookSearchField: View {
    enum Style { case panel, inline }

    let prompt: String
    @Binding var text: String
    var style: Style = .panel

    var body: some View {
        HStack(spacing: NookTheme.Spacing.sm) {
            Image(icon: "magnifyingglass")
                .font(NookTheme.font(11, .medium))
                .foregroundStyle(NookTheme.textTertiary)
                .accessibilityHidden(true)
            TextField(prompt, text: $text).textFieldStyle(.plain)
            if !text.isEmpty {
                Button { text = "" } label: { Image(icon: "xmark.circle.fill") }
                    .buttonStyle(.plain)
                    .foregroundStyle(NookTheme.textTertiary)
                    .accessibilityLabel(tr("button.clear"))
            }
        }
        .padding(.horizontal, style == .inline ? 0 : NookTheme.Spacing.md)
        .frame(height: 24)
    }
}

/// A part of a page that opens on a click, with what it holds on its closed line.
struct SettingsFold<Content: View>: View {
    let title: String
    var summary: String?
    @ViewBuilder var content: () -> Content
    @State private var open = false

    init(_ title: String, summary: String? = nil, keys: [String] = [], @ViewBuilder content: @escaping () -> Content) {
        self.title = title
        self.summary = summary
        self.content = content
    }

    var body: some View {
        Section {
            DisclosureGroup(isExpanded: $open) {
                content()
            } label: {
                HStack {
                    Text(title)
                    Spacer()
                    if !open, let summary { Text(summary).foregroundStyle(NookTheme.textSecondary) }
                }
            }
        }
    }
}

/// A sheet with a form, an icon and title at the top and Done at the bottom.
struct SettingsFormSheet<Icon: View, Content: View>: View {
    let title: String
    let subtitle: String
    @ViewBuilder var icon: () -> Icon
    @ViewBuilder var content: () -> Content
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: NookTheme.Spacing.md) {
                icon().frame(width: 32, height: 32)
                VStack(alignment: .leading, spacing: NookTheme.Spacing.xxs) {
                    Text(title).font(.headline)
                    Text(subtitle).font(NookTheme.TextStyle.detail).foregroundStyle(NookTheme.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer()
            }
            .padding(NookTheme.Spacing.lg)
            Form { content() }
                .formStyle(.grouped)
            HStack {
                Spacer()
                Button(tr("settings2.done")) { dismiss() }
                    .keyboardShortcut(.defaultAction)
            }
            .padding(NookTheme.Spacing.lg)
        }
        .frame(width: 480)
        .frame(minHeight: 420)
    }
}

/// A destructive button that asks first.
struct ConfirmedButton<Label: View>: View {
    let question: String
    let detail: String?
    let confirmTitle: String
    let action: () -> Void
    let label: () -> Label
    @State private var asking = false

    init(question: String, detail: String? = nil, confirmTitle: String, action: @escaping () -> Void,
         @ViewBuilder label: @escaping () -> Label) {
        self.question = question
        self.detail = detail
        self.confirmTitle = confirmTitle
        self.action = action
        self.label = label
    }

    var body: some View {
        Button(role: .destructive, action: { asking = true }, label: label)
            .confirmationDialog(question, isPresented: $asking, titleVisibility: .visible) {
                Button(confirmTitle, role: .destructive, action: action)
                Button(tr("button.cancel"), role: .cancel) {}
            } message: {
                if let detail { Text(detail) }
            }
    }
}

extension ConfirmedButton where Label == Text {
    init(_ title: String, question: String, detail: String? = nil, action: @escaping () -> Void) {
        self.init(question: question, detail: detail, confirmTitle: title, action: action) { Text(title) }
    }
}

extension ConfirmedButton where Label == Image {
    init(symbol: String, title: String, question: String, detail: String? = nil, action: @escaping () -> Void) {
        self.init(question: question, detail: detail, confirmTitle: title, action: action) { Image(icon: symbol) }
    }
}

extension ConfirmedButton {
    func labelled(_ title: String) -> some View { help(title).accessibilityLabel(title) }
}

/// A number with what it counts, as a tile (the statistics).
struct NookStatTile: View {
    let title: String
    let value: String
    let detail: String
    let symbol: String

    var body: some View {
        VStack(alignment: .leading, spacing: NookTheme.Spacing.xs) {
            Label(title, icon: symbol)
                .font(NookTheme.TextStyle.label)
                .foregroundStyle(NookTheme.textSecondary)
            Text(value).font(.title2.weight(.semibold)).monospacedDigit()
            Text(detail).font(NookTheme.TextStyle.detail).foregroundStyle(NookTheme.textSecondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(NookTheme.Spacing.lg)
        .roundedBackground(.background.secondary, radius: NookTheme.Radius.card)
    }
}

extension View {
    /// A section whose content brings its own background (tiles): no row background or insets of the form's.
    func settingsBareSection() -> some View {
        listRowBackground(Color.clear).listRowInsets(EdgeInsets())
    }
}

/// A key as it looks on the keyboard, for a shortcut.
struct Keycap: View {
    let label: String

    var body: some View {
        Text(label)
            .font(.system(size: 12, weight: .medium, design: .rounded))
            .foregroundStyle(NookTheme.textStrong)
            .padding(.horizontal, label.count > 1 ? 9 : 0)
            .frame(minWidth: 24, minHeight: 22)
            .background(
                RoundedRectangle(cornerRadius: NookTheme.Radius.chip, style: .continuous)
                    .fill(NookTheme.smoke)
                    .roundedStrokeBorder(Color.primary.opacity(0.15), radius: NookTheme.Radius.chip)
                    .shadow(color: .black.opacity(0.12), radius: 0, y: 1)
            )
    }
}
