import XCTest

final class LegacyDataTests: XCTestCase {
    private var root: URL!

    override func setUpWithError() throws {
        root = FileManager.default.temporaryDirectory.appendingPathComponent("tabwise-legacy-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: root)
    }

    func testTheOldFolderMovesOverWhenTheNewOneIsMissing() throws {
        let old = root.appendingPathComponent(LegacyData.folderName, isDirectory: true)
        try FileManager.default.createDirectory(at: old, withIntermediateDirectories: true)
        try Data("samples".utf8).write(to: old.appendingPathComponent("samples.bin"))
        let new = root.appendingPathComponent("Tabwise", isDirectory: true)

        LegacyData.moveFolder(to: new)
        XCTAssertFalse(FileManager.default.fileExists(atPath: old.path))
        XCTAssertEqual(try String(contentsOf: new.appendingPathComponent("samples.bin"), encoding: .utf8), "samples")
    }

    func testAnExistingNewFolderIsNeverReplaced() throws {
        let old = root.appendingPathComponent(LegacyData.folderName, isDirectory: true)
        let new = root.appendingPathComponent("Tabwise", isDirectory: true)
        try FileManager.default.createDirectory(at: old, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: new, withIntermediateDirectories: true)
        try Data("new".utf8).write(to: new.appendingPathComponent("file"))

        LegacyData.moveFolder(to: new)
        XCTAssertTrue(FileManager.default.fileExists(atPath: old.path), "the old folder stays when both exist")
        XCTAssertEqual(try String(contentsOf: new.appendingPathComponent("file"), encoding: .utf8), "new")
    }

    func testOldSettingsAreCopiedOnceAndNeverOverwriteNewOnes() throws {
        let suite = "tabwise-legacy-tests-\(UUID().uuidString)"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set("kept", forKey: "chosen")

        LegacyData.copySettings(into: defaults, from: ["chosen": "old", "autocompletePreferences": Data([1, 2])])
        XCTAssertEqual(defaults.string(forKey: "chosen"), "kept")
        XCTAssertEqual(defaults.data(forKey: "autocompletePreferences"), Data([1, 2]))

        defaults.removeObject(forKey: "autocompletePreferences")
        LegacyData.copySettings(into: defaults, from: ["autocompletePreferences": Data([3])])
        XCTAssertNil(defaults.data(forKey: "autocompletePreferences"), "copied only once")
    }
}
