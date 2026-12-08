import XCTest

/// Every text the sources ask for by key exists in all five languages.
final class I18nCoverageTests: XCTestCase {
    /// Literal keys in the sources: `tr("autocomplete.enable")`, `SettingText("…")`, a `noteKey`.
    private func usedKeys() throws -> Set<String> {
        let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("Sources", isDirectory: true)
        let pattern = try NSRegularExpression(pattern: #"(?:tr|trCount|SettingText)\("([a-z][A-Za-z0-9]*(?:\.[A-Za-z0-9_]+)+)""#)
        var keys = Set<String>()
        let walker = FileManager.default.enumerator(at: sources, includingPropertiesForKeys: nil)
        while let url = walker?.nextObject() as? URL {
            guard url.pathExtension == "swift", !url.lastPathComponent.hasPrefix("I18n") else { continue }
            let text = try String(contentsOf: url, encoding: .utf8)
            for match in pattern.matches(in: text, range: NSRange(text.startIndex..., in: text)) {
                if let range = Range(match.range(at: 1), in: text) { keys.insert(String(text[range])) }
            }
        }
        return keys
    }

    func testEveryKeyHasATextInEveryLanguage() throws {
        let keys = try usedKeys()
        XCTAssertGreaterThan(keys.count, 100, "the sources were found")
        for language in AppLanguage.allCases {
            let own = I18n.tables.reduce(into: Set<String>()) { $0.formUnion($1[language]?.keys ?? [:].keys) }
            let missing = keys.subtracting(own).sorted()
            XCTAssertTrue(missing.isEmpty, "\(language.rawValue) lacks: \(missing.joined(separator: ", "))")
        }
    }
}
