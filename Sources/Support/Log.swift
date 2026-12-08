import Foundation
import os

/// Structured logging per area, visible in Console.app (subsystem nl.imdigital.nook.autocomplete). Never log keys,
/// tokens or typed text.
enum Log {
    private static let subsystem = "nl.imdigital.nook.autocomplete"
    static let app = Logger(subsystem: subsystem, category: "app")
    static let storage = Logger(subsystem: subsystem, category: "storage")
    static let autocomplete = Logger(subsystem: subsystem, category: "autocomplete")
    static let resources = Logger(subsystem: subsystem, category: "resources")
}
