import Foundation

/// Measures how well suggestions predict what the user really writes, on this Mac and from their own recorded writing
/// (`CompletionSamples`): each text is cut at a point, the model continues what came before the cut, and the suggestion is
/// held against what the user wrote after it. Nothing leaves the Mac, and a saved report holds numbers only, never text.
///
/// What it does not see: the window around the field (only the words of it a sample keeps), the clipboard, learned phrases
/// that show without the model, and writing ahead. It measures the model and its prompt, so two runs with the same seed can
/// be compared after a change to either.
enum CompletionEvaluation {
    /// One point in a text where a suggestion is asked for.
    struct Case: Equatable, Sendable {
        /// The text before the cut: what the field held.
        var before: String
        /// What the user wrote after the cut, to the end of that line.
        var truth: String
        /// The app the text was written in.
        var app: String
        /// The words of what was around the field (`CompletionSamples.Sample.context`).
        var context: String?
        /// Cut inside a word: the suggestion has to finish it (token healing).
        var midWord: Bool
        /// The recorded text it comes from, left out of the earlier writing the prompt shows.
        var source: CompletionSamples.Sample
    }

    /// Texts shorter than this say too little before the cut.
    static let minimumText = 40
    /// Characters before the cut at least: a field with a few words in it.
    static let minimumBefore = 12
    /// The truth is cut here: a suggestion is a few words.
    static let truthLength = 200
    /// Points per text at most, so one long mail does not decide the result.
    static let casesPerText = 2
    /// The share of cuts made inside a word.
    static let midWordShare = 0.25

    /// Up to `count` cases from `samples`, the same ones for the same samples and seed. Each text gets its own place in the
    /// order and its own cuts from the seed and the text itself, so a text recorded since the last run (Tabwise keeps learning
    /// while it is measured) moves few of the others: most cases stay the same, and `fingerprint` tells whether all did.
    /// - Parameter newerThan: Only texts written after this date (the personal model learned from the ones before).
    static func cases(from samples: [CompletionSamples.Sample], count: Int, seed: UInt64 = 1, newerThan: Date? = nil) -> [Case] {
        let texts = samples
            .filter { sample in sample.text.count >= minimumText && (newerThan.map { sample.date > $0 } ?? true) }
            .map { (sample: $0, key: stableHash($0.app + "\u{1F}" + $0.text, seed: seed)) }
            .sorted { $0.key < $1.key }
        var result: [Case] = []
        for round in 0..<casesPerText {
            for text in texts where result.count < count {
                // Second round: a cut at another place in the same text.
                var random = SplitMix64(seed: text.key &+ UInt64(round))
                if let cut = cut(in: text.sample, random: &random, round: round) { result.append(cut) }
            }
        }
        return result
    }

    /// Which cases a run used, to tell whether two runs measured the very same ones.
    static func fingerprint(_ cases: [Case]) -> String {
        let hash = cases.reduce(UInt64(0)) { stableHash($1.before + "\u{1F}" + $1.truth, seed: $0) }
        return String(hash, radix: 16)
    }

    /// FNV-1a over the UTF-8 bytes, mixed with the seed: the same on every Mac and every launch, unlike `Hasher`.
    static func stableHash(_ text: String, seed: UInt64) -> UInt64 {
        var hash: UInt64 = 0xCBF2_9CE4_8422_2325 ^ seed
        for byte in text.utf8 {
            hash ^= UInt64(byte)
            hash = hash &* 0x0000_0100_0000_01B3
        }
        var mixer = SplitMix64(seed: hash)
        return mixer.next()
    }

    private static func cut(in sample: CompletionSamples.Sample, random: inout SplitMix64, round: Int) -> Case? {
        let text = Array(sample.text)
        // From the end: whether a letter or digit still follows on the same line.
        var wordAhead = [Bool](repeating: false, count: text.count + 1)
        for index in stride(from: text.count - 1, through: 0, by: -1) {
            let character = text[index]
            wordAhead[index] = !character.isNewline && (character.isLetter || character.isNumber || wordAhead[index + 1])
        }
        var spaces: [Int] = []
        var insides: [Int] = []
        for index in minimumBefore..<text.count {
            guard wordAhead[index] else { continue }
            if text[index - 1] == " ", text[index].isLetter || text[index].isNumber {
                spaces.append(index)
            } else if isInsideWord(text, at: index) {
                insides.append(index)
            }
        }
        let midWord = !insides.isEmpty && (spaces.isEmpty || Double.random(in: 0..<1, using: &random) < midWordShare)
        let pool = midWord ? insides : spaces
        guard !pool.isEmpty else { return nil }
        // Each round takes its own part of the text, so two cuts in one text do not land side by side.
        let part = pool.count / casesPerText
        let range = part > 0 ? (round * part)..<((round + 1) * part) : 0..<pool.count
        guard round == 0 || part > 0 else { return nil }
        let index = pool[Int.random(in: range, using: &random)]
        return Case(before: String(text[..<index]), truth: String(restOfLine(text, from: index).prefix(truthLength)),
                    app: sample.app, context: sample.context, midWord: midWord, source: sample)
    }

    /// At least two letters of the word before the cut and two after it, in a word of letters only.
    private static func isInsideWord(_ text: [Character], at index: Int) -> Bool {
        guard index >= 2, index + 1 < text.count else { return false }
        return text[index - 2].isLetter && text[index - 1].isLetter && text[index].isLetter && text[index + 1].isLetter
    }

    private static func restOfLine(_ text: [Character], from index: Int) -> String {
        var end = index
        while end < text.count, !text[end].isNewline { end += 1 }
        return String(text[index..<end])
    }

    // MARK: Scoring

    /// How a suggestion did against what the user wrote.
    struct Outcome: Equatable, Sendable {
        var shown: Bool
        /// Words the user would have taken with the accept-word key before it went wrong.
        var takenWords: Int
        var takenCharacters: Int
        /// Every word of it was right.
        var wholeRight: Bool
        /// The characters of the truth a suggestion of the longest length could have given: what there was to win.
        var possibleCharacters: Int

        var firstWordRight: Bool { takenWords > 0 }
    }

    /// - Parameters:
    ///   - suggestion: The text the suggestion would type at the cursor; nil when nothing was shown.
    ///   - maxWords: The longest suggestion, for `possibleCharacters`.
    static func score(suggestion: String?, truth: String, maxWords: Int) -> Outcome {
        let possible = CompletionSuggestion.chunks(of: Substring(truth)).prefix(max(maxWords, 1)).reduce(0) { $0 + $1.count }
        guard let suggestion, suggestion.contains(where: { !$0.isWhitespace }) else {
            return Outcome(shown: false, takenWords: 0, takenCharacters: 0, wholeRight: false, possibleCharacters: possible)
        }
        // The words are taken one by one, each with the space before it (`CompletionSuggestion.chunks`), for as long as they
        // match what the user wrote. A last word that matches the start of a longer one still counts: the user takes it and
        // types on ("morgen" for "morgenvroeg").
        let truthCharacters = Array(normalized(truth))
        var taken = 0
        var words = 0
        var offset = 0
        var wholeRight = true
        for chunk in CompletionSuggestion.chunks(of: Substring(suggestion)) {
            let characters = Array(normalized(String(chunk)))
            let end = offset + characters.count
            guard end <= truthCharacters.count, Array(truthCharacters[offset..<end]) == characters else {
                wholeRight = false
                break
            }
            offset = end
            taken = end
            words += 1
        }
        return Outcome(shown: true, takenWords: words, takenCharacters: taken, wholeRight: wholeRight, possibleCharacters: possible)
    }

    /// Curly quotes and the like as the plain ones: an app that turns `'` into `’` typed the same thing.
    static func normalized(_ text: String) -> String {
        var result = ""
        result.reserveCapacity(text.count)
        for character in text {
            switch character {
            case "’", "‘", "‚": result.append("'")
            case "“", "”", "„": result.append("\"")
            case "\u{00A0}": result.append(" ")
            default: result.append(character)
            }
        }
        return result
    }

    // MARK: Report

    /// The counts of a group of cases.
    struct Tally: Codable, Equatable, Sendable {
        var cases = 0
        var shown = 0
        var firstWordRight = 0
        var wholeRight = 0
        var takenWords = 0
        var takenCharacters = 0
        var possibleCharacters = 0

        mutating func add(_ outcome: Outcome) {
            cases += 1
            if outcome.shown { shown += 1 }
            if outcome.firstWordRight { firstWordRight += 1 }
            if outcome.wholeRight { wholeRight += 1 }
            takenWords += outcome.takenWords
            takenCharacters += outcome.takenCharacters
            possibleCharacters += outcome.possibleCharacters
        }

        /// The share of what there was to win that suggestions gave: the main number.
        var saved: Double { possibleCharacters > 0 ? Double(takenCharacters) / Double(possibleCharacters) : 0 }
        /// How often a suggestion showed.
        var shownRate: Double { cases > 0 ? Double(shown) / Double(cases) : 0 }
        /// Of the suggestions shown, how many had the right first word.
        var precision: Double { shown > 0 ? Double(firstWordRight) / Double(shown) : 0 }
        /// Of all cases, how often a suggestion showed with a wrong first word: what gets in the way.
        var wrongRate: Double { cases > 0 ? Double(shown - firstWordRight) / Double(cases) : 0 }
        /// Characters given per suggestion shown.
        var charactersPerShown: Double { shown > 0 ? Double(takenCharacters) / Double(shown) : 0 }
    }

    /// The result of one run: settings it ran with and the numbers, no text.
    struct Report: Codable, Equatable, Sendable {
        var date: Date
        var label: String?
        /// The model (`CompletionSource.identity`, a file name or a model id).
        var model: String
        var eagerness: Double
        var maxWords: Int
        var candidates: Int
        /// The personal model (LoRA) ran along.
        var personalModel: Bool
        /// Only texts written after this date were used (the personal model learned from the ones before).
        var textsAfter: Date?
        /// The personal model learned from some of these texts, so it scores better than it will on new writing.
        var leaks: Bool
        var seed: UInt64
        var requested: Int
        /// The cases it measured (`CompletionEvaluation.fingerprint`); nil in reports from before it was kept.
        var fingerprint: String?
        var all = Tally()
        var afterSpace = Tally()
        var midWord = Tally()
        var medianMilliseconds = 0
        var slowMilliseconds = 0

        /// Measured the same way: same seed and count. Texts recorded in between can still swap a few cases (see `sameCases`).
        func comparable(to other: Report) -> Bool { seed == other.seed && requested == other.requested }

        /// Measured on the very same cases.
        func sameCases(as other: Report) -> Bool { comparable(to: other) && fingerprint != nil && fingerprint == other.fingerprint }
    }

    /// Adds up outcomes into a report.
    struct Accumulator {
        var report: Report
        private var milliseconds: [Int] = []

        init(report: Report) { self.report = report }

        mutating func add(_ outcome: Outcome, midWord: Bool, milliseconds time: Int) {
            report.all.add(outcome)
            if midWord { report.midWord.add(outcome) } else { report.afterSpace.add(outcome) }
            milliseconds.append(time)
            let sorted = milliseconds.sorted()
            report.medianMilliseconds = sorted[sorted.count / 2]
            report.slowMilliseconds = sorted[min(sorted.count - 1, Int(Double(sorted.count) * 0.9))]
        }
    }

    /// The reports of earlier runs, newest last.
    static let historyLimit = 30
}

/// A small seeded generator, so the same seed picks the same cuts on every Mac and every run.
struct SplitMix64: RandomNumberGenerator {
    private var state: UInt64

    init(seed: UInt64) { state = seed }

    mutating func next() -> UInt64 {
        state &+= 0x9E37_79B9_7F4A_7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE5_E9B9
        z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
        return z ^ (z >> 31)
    }
}
