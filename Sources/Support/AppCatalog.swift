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

    /// Browsers whose web areas carry a website URL (`site(containing:)`): climbing 40 accessibility ancestors in native
    /// non-browser apps (Notes, Mail, Messages, Terminal) would never find an `AXWebArea`.
    static let browserBundles: Set<String> = chromiumBundles.union([
        "com.apple.Safari", "com.apple.SafariTechnologyPreview", "org.mozilla.firefox", "org.mozilla.firefoxdeveloperedition",
        "org.mozilla.nightly", "app.zen-browser.zen", "com.kagi.kagimacOS", "com.duckduckgo.macos.browser",
        "org.chromium.Chromium", "com.sigmaos.sigmaos.macos", "net.waterfox.waterfox", "org.torproject.torbrowser",
        "io.gitlab.librewolf-community.librewolf", "one.ablaze.floorp",
    ])
}
