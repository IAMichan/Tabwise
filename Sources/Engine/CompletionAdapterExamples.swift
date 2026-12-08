import Foundation

extension CompletionAdapter {
    /// The examples from the user's writing: the texts autocomplete recorded (`CompletionSamples`), each in the layout the
    /// model reads it in. Secrets are taken out (a text that holds one is left out whole), as
    /// are texts of one word and texts seen before.
    static func examples(samples: [CompletionSamples.Sample], builder: PromptBuilder = PromptBuilder()) -> [Example] {
        var result: [Example] = []
        var seen = Set<String>()
        for sample in samples {
            let clean = sample.text.trimmingCharacters(in: .whitespacesAndNewlines)
            guard clean.split(whereSeparator: \.isWhitespace).count >= 2, clean.count <= maxTextLength,
                  CompletionPrivacy.sanitize(clean) == clean, seen.insert(clean).inserted else { continue }
            let input = CompletionContext(before: "")
            result.append(Example(request: CompletionChat.request(context: builder.build(input).context), text: clean))
        }
        return result
    }
}
