import Foundation

/// Where the app keeps its data: ~/Library/Application Support/Tabwise, readable only by the user.
enum TabwisePaths {
    static var supportDirectory: URL = {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let dir = base.appendingPathComponent("Tabwise", isDirectory: true)
        LegacyData.moveFolder(to: dir)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try? FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: dir.path)
        return dir
    }()
}
