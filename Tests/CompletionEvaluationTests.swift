import XCTest

final class CompletionEvaluationTests: XCTestCase {
    private func sample(_ text: String, app: String = "com.apple.mail", date: Date = Date(timeIntervalSince1970: 1_000)) -> CompletionSamples.Sample {
        CompletionSamples.Sample(app: app, text: text, date: date, context: nil)
    }

    private let texts = [
        "Ha Jan, ik kom morgen om tien uur langs met de nieuwe offerte voor het project.",
        "Thanks for the quick reply, I will send the signed contract before Friday afternoon.",
        "Kun je even kijken of de server van de klant nog goed draait na de update van vannacht?",
        "Short one.",
    ]

    // MARK: Cases

    func testSameSeedGivesTheSameCases() {
        let samples = texts.map { sample($0) }
        XCTAssertEqual(CompletionEvaluation.cases(from: samples, count: 6, seed: 7), CompletionEvaluation.cases(from: samples, count: 6, seed: 7))
        XCTAssertNotEqual(CompletionEvaluation.cases(from: samples, count: 6, seed: 7).map(\.before),
                          CompletionEvaluation.cases(from: samples, count: 6, seed: 8).map(\.before))
    }

    func testCutsSplitTheTextIntoWhatCameBeforeAndAfter() {
        let samples = texts.map { sample($0) }
        let cases = CompletionEvaluation.cases(from: samples, count: 6, seed: 3)
        XCTAssertEqual(cases.count, 6, "two cuts in each of the three long texts")
        for item in cases {
            XCTAssertEqual(item.before + item.truth, item.source.text)
            XCTAssertGreaterThanOrEqual(item.before.count, CompletionEvaluation.minimumBefore)
            XCTAssertTrue(item.truth.contains { $0.isLetter })
            if item.midWord {
                XCTAssertTrue(item.before.last!.isLetter && item.truth.first!.isLetter)
            } else {
                XCTAssertEqual(item.before.last, " ")
            }
        }
        XCTAssertFalse(cases.contains { $0.source.text == "Short one." })
    }

    func testTheTruthEndsAtTheEndOfItsLine() {
        let text = "Beste Marieke,\nDank voor je bericht van gisteren over de planning.\nGroet, Michan"
        for item in CompletionEvaluation.cases(from: [sample(text)], count: 2, seed: 5) {
            XCTAssertFalse(item.truth.contains("\n"))
            XCTAssertTrue(text.contains(item.before + item.truth))
        }
    }

    func testOnlyTextsAfterTheDate() {
        let old = sample(texts[0], date: Date(timeIntervalSince1970: 100))
        let new = sample(texts[1], date: Date(timeIntervalSince1970: 300))
        let cases = CompletionEvaluation.cases(from: [old, new], count: 4, seed: 1, newerThan: Date(timeIntervalSince1970: 200))
        XCTAssertFalse(cases.isEmpty)
        XCTAssertTrue(cases.allSatisfy { $0.source == new })
    }

    // MARK: Scoring

    func testWholeSuggestionRight() {
        let outcome = CompletionEvaluation.score(suggestion: "om tien uur", truth: "om tien uur langs met", maxWords: 5)
        XCTAssertTrue(outcome.shown)
        XCTAssertTrue(outcome.wholeRight)
        XCTAssertEqual(outcome.takenWords, 3)
        XCTAssertEqual(outcome.takenCharacters, "om tien uur".count)
        XCTAssertEqual(outcome.possibleCharacters, "om tien uur langs met".count)
    }

    func testWordsAreTakenUntilTheFirstWrongOne() {
        let outcome = CompletionEvaluation.score(suggestion: "om elf uur", truth: "om tien uur", maxWords: 5)
        XCTAssertFalse(outcome.wholeRight)
        XCTAssertEqual(outcome.takenWords, 1)
        XCTAssertEqual(outcome.takenCharacters, 2)
    }

    func testAWrongFirstWordGivesNothing() {
        let outcome = CompletionEvaluation.score(suggestion: "morgen", truth: "vandaag nog", maxWords: 5)
        XCTAssertTrue(outcome.shown)
        XCTAssertFalse(outcome.firstWordRight)
        XCTAssertEqual(outcome.takenCharacters, 0)
    }

    func testAWordThatStartsALongerOneCounts() {
        let outcome = CompletionEvaluation.score(suggestion: "morgen", truth: "morgenvroeg al", maxWords: 5)
        XCTAssertEqual(outcome.takenCharacters, 6)
        XCTAssertTrue(outcome.wholeRight)
    }

    func testFinishingAWordInsideIt() {
        let outcome = CompletionEvaluation.score(suggestion: "gen om tien", truth: "gen om negen", maxWords: 5)
        XCTAssertEqual(outcome.takenWords, 2)
        XCTAssertEqual(outcome.takenCharacters, "gen om".count)
    }

    func testCurlyQuotesCountAsPlainOnes() {
        let outcome = CompletionEvaluation.score(suggestion: "it’s fine", truth: "it's fine by me", maxWords: 5)
        XCTAssertTrue(outcome.wholeRight)
    }

    func testNothingShown() {
        let outcome = CompletionEvaluation.score(suggestion: nil, truth: "een twee drie vier", maxWords: 2)
        XCTAssertFalse(outcome.shown)
        XCTAssertEqual(outcome.possibleCharacters, "een twee".count)
    }

    // MARK: Report

    func testTallyAddsUp() {
        var report = CompletionEvaluation.Report(date: Date(), label: nil, model: "m", eagerness: 0.5, maxWords: 5, candidates: 3,
                                                 personalModel: false, textsAfter: nil, leaks: false, seed: 1, requested: 4)
        var accumulator = CompletionEvaluation.Accumulator(report: report)
        accumulator.add(CompletionEvaluation.score(suggestion: "om tien", truth: "om tien uur", maxWords: 5), midWord: false, milliseconds: 50)
        accumulator.add(CompletionEvaluation.score(suggestion: "fout", truth: "goed zo", maxWords: 5), midWord: false, milliseconds: 70)
        accumulator.add(CompletionEvaluation.score(suggestion: nil, truth: "niets", maxWords: 5), midWord: true, milliseconds: 30)
        accumulator.add(CompletionEvaluation.score(suggestion: "gen", truth: "gen", maxWords: 5), midWord: true, milliseconds: 90)
        report = accumulator.report
        XCTAssertEqual(report.all.cases, 4)
        XCTAssertEqual(report.all.shown, 3)
        XCTAssertEqual(report.all.firstWordRight, 2)
        XCTAssertEqual(report.afterSpace.cases, 2)
        XCTAssertEqual(report.midWord.cases, 2)
        XCTAssertEqual(report.all.precision, 2.0 / 3.0, accuracy: 0.0001)
        XCTAssertEqual(report.all.wrongRate, 0.25, accuracy: 0.0001)
        XCTAssertEqual(report.all.takenCharacters, "om tien".count + "gen".count)
        XCTAssertEqual(report.medianMilliseconds, 70)
    }

    func testReportsWithTheSameCasesCompare() {
        let a = CompletionEvaluation.Report(date: Date(), label: nil, model: "a", eagerness: 0.5, maxWords: 5, candidates: 3,
                                            personalModel: false, textsAfter: nil, leaks: false, seed: 1, requested: 100)
        var b = a
        b.model = "b"
        XCTAssertTrue(a.comparable(to: b))
        b.seed = 2
        XCTAssertFalse(a.comparable(to: b))
    }
}

extension CompletionEvaluationTests {
    func testANewTextMovesFewCases() {
        let base = (0..<40).map { sample("Tekst nummer \($0) gaat over de planning van het project en de offerte voor volgende week.") }
        let before = CompletionEvaluation.cases(from: base, count: 20, seed: 1)
        let after = CompletionEvaluation.cases(from: base + [sample("Een nieuwe tekst die net is opgenomen terwijl er gemeten werd, over iets anders.")], count: 20, seed: 1)
        let kept = Set(before.map(\.before)).intersection(after.map(\.before)).count
        XCTAssertGreaterThanOrEqual(kept, 18)
        XCTAssertEqual(CompletionEvaluation.fingerprint(before), CompletionEvaluation.fingerprint(CompletionEvaluation.cases(from: base, count: 20, seed: 1)))
    }
}
