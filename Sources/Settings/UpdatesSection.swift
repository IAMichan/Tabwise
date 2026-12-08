import SwiftUI

/// Settings › General › Updates: the version, updating by itself, and checking now.
struct UpdatesSection: View {
    @ObservedObject private var updates = UpdateState.shared

    var body: some View {
        Section {
            if updates.isAvailable {
                SettingToggle(tr("app.updates.automatic"), detail: tr("app.updates.automaticDetail"), isOn: automatic)
                LabeledContent(tr("app.updates.version", updates.version)) {
                    Button(tr("app.updates.checkNow")) { updates.check() }
                }
            } else {
                LabeledContent(tr("app.updates.version", updates.version)) { EmptyView() }
                SettingNote(tr("app.updates.fromSource"))
            }
        } header: {
            SettingsSectionTitle(tr("app.updates.title"))
        }
    }

    private var automatic: Binding<Bool> {
        Binding { updates.automaticallyUpdates } set: { updates.setAutomaticallyUpdates($0) }
    }
}
