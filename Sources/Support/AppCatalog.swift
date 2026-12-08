import Foundation

/// The browsers the app knows by bundle ID. Chromium builds its accessibility tree for web pages only when a client asks
/// for it (`AutocompleteField.wake`).
enum AppCatalog {
    /// Browsers built on Chromium, by bundle ID. Plain Chromium builds its tree without being asked.
    static let chromiumBundles: Set<String> = [
        "com.google.Chrome", "com.microsoft.edgemac", "com.brave.Browser", "company.thebrowser.Browser",
        "com.google.Chrome.beta", "com.google.Chrome.canary", "com.vivaldi.Vivaldi", "com.operasoftware.Opera",
        "ai.perplexity.comet", "com.openai.atlas",
    ]
}
