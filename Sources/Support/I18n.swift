import Foundation
import SwiftUI

/// Supported languages for the app interface.
public enum AppLanguage: String, CaseIterable, Identifiable, Sendable {
    case en, nl, de, fr, es

    public var id: String { rawValue }

    public var displayName: String {
        switch self {
        case .en: return "English"
        case .nl: return "Nederlands"
        case .de: return "Deutsch"
        case .fr: return "Français"
        case .es: return "Español"
        }
    }
}

/// The app's texts in five languages. The language follows the Mac's preferred languages unless one is chosen.
public final class I18n: ObservableObject, @unchecked Sendable {
    public static let shared = I18n()

    @Published public var language: AppLanguage {
        didSet {
            UserDefaults.standard.set(language.rawValue, forKey: "appLanguage")
            lock.lock(); active = language; lock.unlock()
        }
    }

    private let lock = NSLock()
    private var active: AppLanguage
    private var resolved: [AppLanguage: [String: String]] = [:]

    private init() {
        let saved = UserDefaults.standard.string(forKey: "appLanguage").flatMap(AppLanguage.init(rawValue:))
        let preferred = Locale.preferredLanguages.first.map { String($0.prefix(2)).lowercased() }.flatMap(AppLanguage.init(rawValue:))
        let initial = saved ?? preferred ?? .en
        active = initial
        language = initial
    }

    /// Every table of texts; an earlier table wins over a later one.
    static var tables: [[AppLanguage: [String: String]]] { [appTranslations, autocompleteTranslations, sharedTranslations] }

    var currentLanguage: AppLanguage {
        lock.lock(); defer { lock.unlock() }
        return active
    }

    /// One language's texts, with English (and then Dutch) underneath for a key it lacks.
    private func texts(for language: AppLanguage) -> [String: String] {
        lock.lock(); defer { lock.unlock() }
        if let texts = resolved[language] { return texts }
        var texts: [String: String] = [:]
        let order = [language] + [AppLanguage.en, .nl].filter { $0 != language }
        for lang in order {
            for table in Self.tables {
                if let own = table[lang] { texts.merge(own) { existing, _ in existing } }
            }
        }
        resolved[language] = texts
        return texts
    }

    private static let locales = Dictionary(uniqueKeysWithValues: AppLanguage.allCases.map { ($0, Locale(identifier: $0.rawValue)) })

    public static func lookup(_ key: String, for language: AppLanguage) -> String {
        shared.texts(for: language)[key] ?? key
    }

    static func text(_ key: String, _ args: [CVarArg], for language: AppLanguage) -> String {
        let format = lookup(key, for: language)
        if args.isEmpty { return format }
        return String(format: format, locale: locales[language], arguments: args)
    }
}

/// Translates a key to the active language.
public func tr(_ key: String) -> String {
    I18n.lookup(key, for: I18n.shared.currentLanguage)
}

/// Translates a key to the active language and fills in the arguments.
public func tr(_ key: String, _ args: CVarArg...) -> String {
    I18n.text(key, args, for: I18n.shared.currentLanguage)
}

/// Translates a text with a count: `key.one` for exactly one when the language has it ("1 day"), else `key` ("%ld days").
public func trCount(_ key: String, _ count: Int) -> String {
    let language = I18n.shared.currentLanguage
    let one = key + ".one"
    if count == 1, I18n.lookup(one, for: language) != one { return I18n.lookup(one, for: language) }
    return I18n.text(key, [count], for: language)
}
