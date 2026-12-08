import SwiftUI

/// Settings › Style › About you: facts the user writes about themselves (name, work, people, places). The ones that fit
/// what is being written go along with each suggestion (`AboutYou.pick`), so a greeting, a signature or an address comes
/// out right.
struct AboutYouSection: View {
    @ObservedObject private var store = AutocompleteStore.shared
    @State private var newFact = ""

    var body: some View {
        Section {
            ForEach(Array(store.prefs.aboutYou.enumerated()), id: \.offset) { index, _ in
                HStack {
                    TextField("", text: factBinding(index))
                        .labelsHidden()
                        .settingsField()
                    Button {
                        store.prefs.aboutYou.remove(at: index)
                    } label: {
                        Image(icon: "minus.circle")
                    }
                    .buttonStyle(.tabwiseBorderless)
                    .help(tr("autocomplete.about.remove"))
                    .accessibilityLabel(tr("autocomplete.about.remove"))
                }
            }
            HStack {
                TextField("", text: $newFact, prompt: Text(tr("autocomplete.about.placeholder")).foregroundStyle(TabwiseTheme.textTertiary))
                    .labelsHidden()
                    .settingsField()
                    .onSubmit(add)
                Button(tr("autocomplete.about.add"), action: add)
                    .disabled(newFact.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            if !store.prefs.memoryContext {
                SettingNote(tr("autocomplete.about.off"), tone: .warning)
            }
        } header: {
            SettingsSectionTitle(tr("autocomplete.about.title"), info: tr("autocomplete.about.info"))
        }
    }

    private func factBinding(_ index: Int) -> Binding<String> {
        Binding {
            store.prefs.aboutYou.indices.contains(index) ? store.prefs.aboutYou[index] : ""
        } set: { text in
            guard store.prefs.aboutYou.indices.contains(index) else { return }
            store.prefs.aboutYou[index] = text
        }
    }

    private func add() {
        let fact = newFact.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !fact.isEmpty else { return }
        store.prefs.aboutYou = AboutYou.cleaned(store.prefs.aboutYou + [fact])
        newFact = ""
    }
}
