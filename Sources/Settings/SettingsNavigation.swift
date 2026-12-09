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
        case .style: return "text.bubble.fill"
        case .playground: return "keyboard.fill"
        case .stats: return "chart.bar.fill"
        }
    }
}

/// The physical memory of this Mac in whole gigabytes, for which models it can run.
enum SystemMemory {
    nonisolated static let gigabytes = Int(ProcessInfo.processInfo.physicalMemory / 1_073_741_824)
}
