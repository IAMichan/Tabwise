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
        case .done: return TabwiseTheme.mint
        case .todo: return TabwiseTheme.textTertiary
        case .warning: return TabwiseTheme.amber
        case .error: return TabwiseTheme.coral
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
        HStack(spacing: TabwiseTheme.Spacing.lg) {
            Image(icon: state.symbol)
                .font(TabwiseTheme.font(17))
                .foregroundStyle(state.color)
                .frame(width: 22)
            VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xxs) {
                Text(title)
                if !detail.isEmpty {
                    Text(detail)
                        .font(TabwiseTheme.TextStyle.detail)
                        .foregroundStyle(state == .warning || state == .error ? state.color : TabwiseTheme.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: TabwiseTheme.Spacing.md)
            trailing().controlSize(.small)
        }
        .padding(.vertical, TabwiseTheme.Spacing.xxs)
    }
}

/// Something that stands in the way, on a card of notices: an amber sign, a title, a line under it and what settles it.
struct NoticeRow<Trailing: View>: View {
    let title: String
    let detail: String
    @ViewBuilder var trailing: () -> Trailing

    var body: some View {
        HStack(alignment: .center, spacing: TabwiseTheme.Spacing.md) {
            Image(icon: "exclamationmark.triangle.fill")
                .font(TabwiseTheme.font(15))
                .foregroundStyle(TabwiseTheme.amber)
                .frame(width: 22)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xxs) {
                Text(title).fontWeight(.medium)
                if !detail.isEmpty {
                    Text(detail)
                        .font(TabwiseTheme.TextStyle.detail)
                        .foregroundStyle(TabwiseTheme.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: TabwiseTheme.Spacing.md)
            HStack(spacing: TabwiseTheme.Spacing.sm) { trailing() }.controlSize(.small)
        }
        .padding(.vertical, TabwiseTheme.Spacing.xxs)
    }
}

/// A title with its explanation under it.
struct SettingRowText: View {
    let title: String
    let detail: String

    var body: some View {
        VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xxs) {
            Text(title).foregroundStyle(TabwiseTheme.paper)
            if !detail.isEmpty { SettingsExplanation(text: detail) }
        }
    }
}

/// An explanation in secondary text.
struct SettingsExplanation: View {
    let text: String

    var body: some View {
        Text(text)
            .font(TabwiseTheme.TextStyle.detail)
            .foregroundStyle(TabwiseTheme.textSecondary)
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

/// A section's title. What the section is about sits behind an ⓘ next to it, so a page reads as its settings and not
/// as paragraphs about them.
struct SettingsSectionTitle: View {
    let title: String
    var info: String?

    init(_ title: String, info: String? = nil) {
        self.title = title
        self.info = info
    }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: TabwiseTheme.Spacing.xs) {
            Text(title)
            if let info, !info.isEmpty { SettingsInfoButton(text: info) }
        }
    }
}

/// An ⓘ that shows a longer explanation in a popover.
struct SettingsInfoButton: View {
    let text: String
    var tint: Color = TabwiseTheme.textTertiary
    @State private var shown = false

    var body: some View {
        Button { shown.toggle() } label: {
            Image(icon: "info.circle")
                .font(TabwiseTheme.TextStyle.detail)
                .foregroundStyle(tint)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(text)
        .accessibilityLabel(tr("settings.info.more"))
        .accessibilityHint(text)
        .popover(isPresented: $shown, arrowEdge: .bottom) {
            Text(text)
                .font(TabwiseTheme.TextStyle.body)
                .foregroundStyle(TabwiseTheme.textStrong)
                .fixedSize(horizontal: false, vertical: true)
                .frame(width: 300, alignment: .leading)
                .padding(TabwiseTheme.Spacing.lg)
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
        HStack(spacing: TabwiseTheme.Spacing.xs) {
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
        HStack(alignment: .firstTextBaseline, spacing: TabwiseTheme.Spacing.xs) {
            if let symbol { Image(icon: symbol).accessibilityHidden(true) }
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .font(TabwiseTheme.TextStyle.detail)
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
        case .info: return TabwiseTheme.textSecondary
        case .success: return TabwiseTheme.mint
        case .warning: return TabwiseTheme.amber
        case .error: return TabwiseTheme.coral
        }
    }
}

/// "In use", next to the model that runs now.
struct InUseLabel: View {
    let title: String

    init(_ title: String) { self.title = title }

    var body: some View {
        Label(title, icon: "checkmark.circle.fill")
            .font(TabwiseTheme.TextStyle.label)
            .foregroundStyle(TabwiseTheme.mint)
            .lineLimit(1)
            .fixedSize()
    }
}

/// A small tag.
struct TabwiseTag: View {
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
            .font(size == .small ? TabwiseTheme.TextStyle.caption : TabwiseTheme.TextStyle.label)
            .foregroundStyle(tint ?? TabwiseTheme.textSecondary)
            .lineLimit(1)
            .padding(.horizontal, size == .small ? TabwiseTheme.Spacing.xs : TabwiseTheme.Spacing.sm)
            .padding(.vertical, size == .small ? 1 : TabwiseTheme.Spacing.xxs)
            .roundedBackground(tint.map { $0.opacity(0.14) } ?? TabwiseTheme.smoke, radius: TabwiseTheme.Radius.chip)
            .fixedSize()
    }
}

/// A spinner with what is going on.
struct BusyLine: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        HStack(spacing: TabwiseTheme.Spacing.sm) {
            ProgressView().controlSize(.small)
            Text(text).font(TabwiseTheme.TextStyle.detail).foregroundStyle(TabwiseTheme.textSecondary)
        }
    }
}

/// A search box.
struct TabwiseSearchField: View {
    enum Style { case panel, inline }

    let prompt: String
    @Binding var text: String
    var style: Style = .panel

    var body: some View {
        HStack(spacing: TabwiseTheme.Spacing.sm) {
            Image(icon: "magnifyingglass")
                .font(TabwiseTheme.font(11, .medium))
                .foregroundStyle(TabwiseTheme.textTertiary)
                .accessibilityHidden(true)
            TextField(prompt, text: $text).textFieldStyle(.plain)
            if !text.isEmpty {
                Button { text = "" } label: { Image(icon: "xmark.circle.fill") }
                    .buttonStyle(.plain)
                    .foregroundStyle(TabwiseTheme.textTertiary)
                    .accessibilityLabel(tr("button.clear"))
            }
        }
        .padding(.horizontal, style == .inline ? 0 : TabwiseTheme.Spacing.md)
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
                    if !open, let summary { Text(summary).foregroundStyle(TabwiseTheme.textSecondary) }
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
            HStack(spacing: TabwiseTheme.Spacing.md) {
                icon().frame(width: 32, height: 32)
                VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xxs) {
                    Text(title).font(.headline)
                    Text(subtitle).font(TabwiseTheme.TextStyle.detail).foregroundStyle(TabwiseTheme.textSecondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer()
            }
            .padding(TabwiseTheme.Spacing.lg)
            Form { content() }
                .formStyle(.grouped)
            HStack {
                Spacer()
                Button(tr("settings2.done")) { dismiss() }
                    .keyboardShortcut(.defaultAction)
            }
            .padding(TabwiseTheme.Spacing.lg)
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
struct TabwiseStatTile: View {
    let title: String
    let value: String
    let detail: String
    let symbol: String

    var body: some View {
        VStack(alignment: .leading, spacing: TabwiseTheme.Spacing.xs) {
            Label(title, icon: symbol)
                .font(TabwiseTheme.TextStyle.label)
                .foregroundStyle(TabwiseTheme.textSecondary)
            Text(value).font(.title2.weight(.semibold)).monospacedDigit()
            Text(detail).font(TabwiseTheme.TextStyle.detail).foregroundStyle(TabwiseTheme.textSecondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

/// A key as it looks on the keyboard, for a shortcut.
struct Keycap: View {
    let label: String

    var body: some View {
        Text(label)
            .font(.system(size: 12, weight: .medium, design: .rounded))
            .foregroundStyle(TabwiseTheme.textStrong)
            .padding(.horizontal, label.count > 1 ? 9 : 0)
            .frame(minWidth: 24, minHeight: 22)
            .background(
                RoundedRectangle(cornerRadius: TabwiseTheme.Radius.chip, style: .continuous)
                    .fill(TabwiseTheme.smoke)
                    .roundedStrokeBorder(Color.primary.opacity(0.15), radius: TabwiseTheme.Radius.chip)
                    .shadow(color: .black.opacity(0.12), radius: 0, y: 1)
            )
    }
}
