import Foundation

/// Runtime-switchable localization helper backed by Apple's compiled Xcode String Catalog
/// (`Localizable.xcstrings` -> `en.lproj` & `zh-Hans.lproj` in `Bundle.module`).
/// Core emits structured error/reason/state identifiers; this layer maps them into localized copy.
public enum AppLanguage: String, CaseIterable, Sendable {
    case system = "system"
    case english = "en"
    case simplifiedChinese = "zh-Hans"

    public static func resolveEffective(preference: String?) -> AppLanguage {
        if let pref = preference {
            if pref == "zh-Hans" { return .simplifiedChinese }
            if pref == "en" { return .english }
        }
        for locale in Locale.preferredLanguages {
            let norm = locale.replacingOccurrences(of: "_", with: "-")
            let parts = norm.split(separator: "-").map(String.init)
            guard let lang = parts.first?.lowercased() else { continue }
            if lang == "en" { return .english }
            if lang == "zh" {
                let rest = parts.dropFirst()
                if rest.contains(where: { $0.caseInsensitiveCompare("Hans") == .orderedSame }) {
                    return .simplifiedChinese
                }
                if rest.contains(where: { $0.caseInsensitiveCompare("Hant") == .orderedSame }) {
                    continue
                }
                if rest.contains(where: { ["TW", "HK", "MO"].contains($0.uppercased()) }) {
                    continue
                }
                return .simplifiedChinese
            }
        }
        return .english
    }
}

public enum L10n {
    /// Translate a key using the active language bundle compiled from `Localizable.xcstrings`.
    public static func t(_ key: String, language: AppLanguage = .english) -> String {
        let langCode = language == .simplifiedChinese ? "zh-Hans" : "en"
        if let lprojPath = Bundle.module.path(forResource: langCode, ofType: "lproj"),
           let langBundle = Bundle(path: lprojPath)
        {
            let value = langBundle.localizedString(forKey: key, value: nil, table: "Localizable")
            if value != key {
                return value
            }
        }
        return NSLocalizedString(key, tableName: "Localizable", bundle: .module, comment: "")
    }

    public static func reasonTitle(_ code: String, language: AppLanguage) -> String {
        t("reason.\(code)", language: language)
    }

    public static func errorTitle(_ kind: String, language: AppLanguage) -> String {
        t("error.\(kind.lowercased()).title", language: language)
    }

    public static func errorDescription(_ kind: String, language: AppLanguage) -> String {
        t("error.\(kind.lowercased()).desc", language: language)
    }

    public static func subjectTypeLabel(_ type: String, language: AppLanguage) -> String {
        t("subject.\(type)", language: language)
    }

    public static func stateLabel(_ state: String, language: AppLanguage) -> String {
        t("state.\(state.lowercased())", language: language)
    }

    public static func issueStatusLabel(_ status: String, language: AppLanguage) -> String {
        t("issue_status.\(status.lowercased())", language: language)
    }
}
