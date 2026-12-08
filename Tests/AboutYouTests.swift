import XCTest

final class AboutYouTests: XCTestCase {
    private let facts = [
        "My name is Sam de Vries",
        "I work at Acme as a designer",
        "My sister Lotte lives in Utrecht",
        "Our office is at Keizersgracht 12, Amsterdam",
        "I play football on Thursdays",
    ]

    func testTheFactsTheWritingIsAboutComeFirstThenTheTopOfTheList() {
        let picked = AboutYou.pick(facts, for: "Mail to Lotte\nHoi Lotte, kom je zaterdag naar Utrecht", background: 1)
        XCTAssertEqual(picked.first, "My sister Lotte lives in Utrecht", "what the writing is about goes first")
        XCTAssertTrue(picked.contains("My name is Sam de Vries"), "the top of the list always goes along")
        XCTAssertFalse(picked.contains("I play football on Thursdays"), "unrelated facts stay out")
    }

    func testWithoutAMatchOnlyTheTopOfTheListGoes() {
        XCTAssertEqual(AboutYou.pick(facts, for: "Weather today", background: 2),
                       ["My name is Sam de Vries", "I work at Acme as a designer"])
        XCTAssertEqual(AboutYou.pick([], for: "anything"), [])
    }

    func testTheBudgetAndLimitHold() {
        let many = (0..<20).map { "Project number \($0) is about invoices for clients" }
        let picked = AboutYou.pick(many, for: "invoices for clients", limit: 5, characters: 10_000)
        XCTAssertEqual(picked.count, 5)
        let tight = AboutYou.pick(many, for: "invoices for clients", characters: 120)
        XCTAssertLessThanOrEqual(tight.reduce(0) { $0 + $1.count + 24 }, 120)
        XCTAssertFalse(tight.isEmpty)
    }

    func testFactsAreKeptCleanOnePerLine() {
        XCTAssertEqual(AboutYou.cleaned(["  My name is Sam ", "", "my name is sam", "Line one\nline two"]),
                       ["My name is Sam", "Line one line two"])
    }
}
