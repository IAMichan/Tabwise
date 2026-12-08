import Foundation
import Security

/// Secrets in the login Keychain, one generic-password item per account. Values are trimmed first.
/// The data-protection keychain is deliberately not used: it needs a signed build with a keychain access group, and the
/// app is also run unsigned from source.
enum SecretStore {
    static let service = "nl.imdigital.tabwise"

    /// The secret, trimmed; nil when missing or empty.
    static func read(_ account: String) -> String? {
        if let value = readOwn(account) { return value }
        // Kept by the app under its old name: saved under the new one, so it is asked for only once.
        guard let legacy = LegacyData.secret(account) else { return nil }
        write(legacy, account: account)
        return legacy
    }

    private static func readOwn(_ account: String) -> String? {
        var query = base(account)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess, let data = result as? Data,
              let value = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
              !value.isEmpty else { return nil }
        return value
    }

    /// Saves the secret in place (adding the item only when there is none); an empty value removes it.
    @discardableResult
    static func write(_ value: String, account: String) -> OSStatus {
        let cleaned = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleaned.isEmpty else { return SecItemDelete(base(account) as CFDictionary) }
        let data = Data(cleaned.utf8)
        let status = SecItemUpdate(base(account) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        guard status == errSecItemNotFound else { return status }
        var add = base(account)
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        return SecItemAdd(add as CFDictionary, nil)
    }

    private static func base(_ account: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: account]
    }
}
