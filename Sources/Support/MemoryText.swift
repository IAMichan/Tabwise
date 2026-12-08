import Foundation

/// Content words of a text, for matching writing samples to what is being written (Dutch, English, German, French,
/// Spanish).
enum MemoryText {
    /// Content words, lowercased, without accents, lightly stemmed, so "afspraken" and "afspraak" or "meetings" and
    /// "meeting" meet.
    static func tokens(_ text: String) -> Set<String> {
        TextKit.tokens(text, stem: true, stopwords: TextKit.stopwords, minLength: 3, minNumberLength: 2)
    }
}
