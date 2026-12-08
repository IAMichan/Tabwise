import Foundation
import SwiftUI

/// Which Settings page is open, so a page can send the user to another one.
@MainActor
final class SettingsNavigation: ObservableObject {
    static let shared = SettingsNavigation()

    @Published var page: AutocompleteSettingsTab = .general
}

extension AutocompleteSettingsTab {
    var symbol: String {
        switch self {
        case .general: return "gearshape.fill"
        case .apps: return "square.grid.2x2.fill"
        case .style: return "text.quote"
        case .playground: return "keyboard.fill"
        case .stats: return "chart.bar.fill"
        }
    }

    /// One line under the page's title: what the page is for.
    var lead: String {
        switch self {
        case .general: return tr("settings.lead.general")
        case .apps: return tr("settings.lead.apps")
        case .style: return tr("settings.lead.style")
        case .playground: return tr("settings.lead.playground")
        case .stats: return tr("settings.lead.stats")
        }
    }
}

/// The physical memory of this Mac in whole gigabytes, for which models it can run.
enum SystemMemory {
    nonisolated static let gigabytes = Int(ProcessInfo.processInfo.physicalMemory / 1_073_741_824)
}
