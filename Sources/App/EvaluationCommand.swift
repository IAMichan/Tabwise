import AppKit

/// `Tabwise --evaluate`: measures suggestions against the user's own recorded writing (see `CompletionEvaluation`) and quits,
/// without the menu bar icon, the key listener or updates. Run the binary inside the app, so it reads the same settings,
/// models and (with the Keychain's key) the same recorded texts:
///
///     /Applications/Tabwise.app/Contents/MacOS/Tabwise --evaluate [--cases 100] [--seed 1] [--label "new prompt"] [--details] [--remote]
///
/// The report goes to standard output as JSON, a summary with the change since the last comparable run to standard error.
/// `--details` adds every case with its text, the suggestion and the outcome: that is the user's own writing, so it is only
/// printed, never saved. The report itself (numbers only) is kept under Settings › Playground with the earlier runs.
@MainActor
enum EvaluationCommand {
    static var requested: Bool { CommandLine.arguments.contains("--evaluate") }

    static func run() {
        let arguments = CommandLine.arguments
        func value(_ name: String) -> String? {
            guard let index = arguments.firstIndex(of: name), index + 1 < arguments.count else { return nil }
            return arguments[index + 1]
        }
        let count = value("--cases").flatMap(Int.init) ?? 100
        let seed = value("--seed").flatMap(UInt64.init) ?? 1
        let label = value("--label")
        let details = arguments.contains("--details")
        let remote = arguments.contains("--remote")

        Task { @MainActor in
            var cases: [[String: Any]] = []
            do {
                let previous = AutocompleteStore.shared.evaluations
                let report = try await AutocompleteController.shared.evaluate(
                    count: count, seed: seed, label: label, allowRemote: remote,
                    progress: { done, all in
                        if done == all || done % 10 == 0 { printError("\(done)/\(all)") }
                    },
                    each: details ? { item, suggestion, outcome in
                        cases.append(["before": String(item.before.suffix(200)), "truth": item.truth, "suggestion": suggestion as Any,
                                      "midWord": item.midWord, "app": item.app, "takenCharacters": outcome.takenCharacters,
                                      "takenWords": outcome.takenWords, "wholeRight": outcome.wholeRight])
                    } : nil)
                AutocompleteStore.shared.addEvaluation(report)
                printError(summary(report, previous: previous.last { $0.comparable(to: report) }))
                let encoder = JSONEncoder()
                encoder.dateEncodingStrategy = .iso8601
                encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
                var output = try JSONSerialization.jsonObject(with: encoder.encode(report)) as? [String: Any] ?? [:]
                if details { output["cases"] = cases }
                let data = try JSONSerialization.data(withJSONObject: output, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
                FileHandle.standardOutput.write(data + Data("\n".utf8))
                quit(0)
            } catch let problem as AutocompleteController.EvaluationProblem {
                switch problem {
                case .noModel: printError("No model: choose one in Settings › General.")
                case .modelDidNotLoad: printError("The model did not load. Is autocomplete turned on in Settings?")
                case .remoteModel: printError("The model runs outside this Mac and would get your recorded texts. Add --remote to measure it anyway.")
                case .tooFewTexts: printError("Too few recorded texts to measure with (\(AutocompleteController.minimumEvaluationCases) needed). Turn on learning and write a while.")
                }
                quit(1)
            } catch {
                printError(error.localizedDescription)
                quit(1)
            }
        }
    }

    static func summary(_ report: CompletionEvaluation.Report, previous: CompletionEvaluation.Report?) -> String {
        func percent(_ value: Double) -> String { String(format: "%.1f%%", value * 100) }
        func change(_ now: Double, _ before: Double?) -> String {
            guard let before else { return "" }
            return String(format: "  (%+.1f)", (now - before) * 100)
        }
        let all = report.all
        let old = previous?.all
        var lines = [
            "Model: \(report.model)  eagerness \(report.eagerness)  max \(report.maxWords) words  \(report.candidates) candidates"
                + (report.personalModel ? "  personal model" : ""),
            "Cases: \(all.cases) (\(report.afterSpace.cases) after a space, \(report.midWord.cases) inside a word), seed \(report.seed)",
            "Typing saved:     \(percent(all.saved))\(change(all.saved, old?.saved))",
            "Shown:            \(percent(all.shownRate))\(change(all.shownRate, old?.shownRate))",
            "First word right: \(percent(all.precision)) of shown\(change(all.precision, old?.precision))",
            "Wrong shown:      \(percent(all.wrongRate)) of cases\(change(all.wrongRate, old?.wrongRate))",
            "Time:             \(report.medianMilliseconds) ms median, \(report.slowMilliseconds) ms at 90%",
        ]
        if report.leaks { lines.append("Note: the personal model learned from these texts, so this scores higher than new writing would.") }
        if let previous {
            lines.append("Compared with \(previous.label ?? "the run of") \(previous.date.formatted(date: .abbreviated, time: .shortened))"
                + (report.sameCases(as: previous) ? ", on the same cases." : "; texts recorded since then changed some cases."))
        }
        return lines.joined(separator: "\n")
    }

    /// Quits without running the C++ teardown: llama.cpp's Metal device asserts when it is freed with a model still loaded.
    /// Everything is written by now (the report is saved synchronously, the output handles are unbuffered).
    private static func quit(_ code: Int32) -> Never { _exit(code) }

    private static func printError(_ text: String) {
        FileHandle.standardError.write(Data((text + "\n").utf8))
    }
}
