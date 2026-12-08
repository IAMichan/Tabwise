import Foundation
import Security

/// The app was called Nook Autocomplete before it became Tabwise. What that version kept is taken along once, so nothing
/// is lost: its folder in Application Support is moved, its settings copied, and its Keychain items (the key of the
/// writing samples, API keys) read on first use and saved under the new name.
enum LegacyData {
    static let bundleID = "nl.imdigital.nook.autocomplete"
    static let folderName = "Nook Autocomplete"
    static let keychainService = "nl.imdigital.nook.autocomplete"

    /// Moves the old folder to `folder` when only the old one exists. Runs before anything is written to the new folder.
    static func moveFolder(to folder: URL, fileManager: FileManager = .default) {
        let old = folder.deletingLastPathComponent().appendingPathComponent(folderName, isDirectory: true)
        guard !fileManager.fileExists(atPath: folder.path), fileManager.fileExists(atPath: old.path) else { return }
        do {
            try fileManager.moveItem(at: old, to: folder)
        } catch {
            Log.storage.error("could not move the old data folder: \(error.localizedDescription, privacy: .public)")
        }
    }

    private static let copiedKey = "copiedSettingsFromNookAutocomplete"

    /// Copies the old version's settings into `defaults` once; a setting already there wins.
    static func copySettings(into defaults: UserDefaults = .standard, from old: [String: Any]? = nil) {
        guard !defaults.bool(forKey: copiedKey) else { return }
        defaults.set(true, forKey: copiedKey)
        let values = old ?? defaults.persistentDomain(forName: bundleID) ?? [:]
        for (key, value) in values where defaults.object(forKey: key) == nil {
            defaults.set(value, forKey: key)
        }
    }

    /// A secret the old version kept under its own Keychain service; nil when there is none.
    static func secret(_ account: String) -> String? {
        let query: [String: Any] = [kSecClass as String: kSecClassGenericPassword,
                                    kSecAttrService as String: keychainService,
                                    kSecAttrAccount as String: account,
                                    kSecReturnData as String: true,
                                    kSecMatchLimit as String: kSecMatchLimitOne]
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess, let data = result as? Data,
              let value = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
              !value.isEmpty else { return nil }
        return value
    }
}
