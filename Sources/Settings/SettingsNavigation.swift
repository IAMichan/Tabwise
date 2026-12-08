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
        case .general: return "gearshape"
        case .apps: return "square.grid.2x2"
        case .style: return "text.quote"
        case .playground: return "keyboard"
        case .stats: return "chart.bar"
        }
    }
}

/// The physical memory of this Mac in whole gigabytes, for which models it can run.
enum SystemMemory {
    nonisolated static let gigabytes = Int(ProcessInfo.processInfo.physicalMemory / 1_073_741_824)
}
