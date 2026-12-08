import Foundation

/// The facts the user wrote about themselves in Settings (`CompletionPreferences.aboutYou`), and which of them go along with
/// a suggestion: the ones the writing is about first, then the first few of the list (name, work), so a signature or a
/// greeting still fits. Picked the way Nook picks its memories for autocomplete: unrelated facts pull the model toward other
/// people and other subjects, so only what fits goes in, within a small budget.
enum AboutYou {
    /// The facts for writing in `context` (the window, the screen around the field, the text so far; see
    /// `CompletionContext.topic`), most relevant first.
    /// - Parameters:
    ///   - limit: facts at most.
    ///   - background: facts from the top of the list added when they fit, whatever the writing is about.
    ///   - characters: the characters they may take together.
    static func pick(_ facts: [String], for context: String, limit: Int = 8, background: Int = 3,
                     characters: Int = 900) -> [String] {
        let items = cleaned(facts)
        guard !items.isEmpty else { return [] }
        let words = MemoryText.tokens(context)
        var scored: [(index: Int, score: Double)] = []
        if !words.isEmpty {
            for (index, item) in items.enumerated() {
                let have = MemoryText.tokens(item)
                guard !have.isEmpty else { continue }
                let common = words.filter { word in
                    have.contains(word) || (word.count >= 5 && have.contains { $0.hasPrefix(word) || word.hasPrefix($0) })
                }
                guard !common.isEmpty else { continue }
                scored.append((index, Double(common.count) / Double(min(have.count, words.count)) * 1.2))
            }
        }
        var chosen: [Int] = []
        var used = 0
        // Ties keep the user's own order: a fact higher in the list matters more to them.
        for entry in scored.sorted(by: { ($0.score, -$0.index) > ($1.score, -$1.index) }) {
            guard chosen.count < limit else { break }
            let length = items[entry.index].count + 24
            if used + length > characters, !chosen.isEmpty { continue }
            chosen.append(entry.index)
            used += length
        }
        for index in items.indices.prefix(background) where !chosen.contains(index) && chosen.count < limit {
            let length = items[index].count + 24
            guard used + length <= characters else { continue }
            chosen.append(index)
            used += length
        }
        return chosen.map { items[$0] }
    }

    /// The facts as kept: trimmed, one line each, without empty ones or doubles.
    static func cleaned(_ facts: [String]) -> [String] {
        var seen = Set<String>()
        return facts.compactMap { fact in
            let line = fact.split(whereSeparator: \.isNewline).joined(separator: " ").trimmingCharacters(in: .whitespaces)
            guard !line.isEmpty, seen.insert(line.lowercased()).inserted else { return nil }
            return line
        }
    }
}
