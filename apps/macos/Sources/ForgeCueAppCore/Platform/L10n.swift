import ForgeCueFFI
import Foundation

/// Runtime-switchable localization helper backed by Apple's Xcode String Catalog
/// (`Localizable.xcstrings` -> `en.lproj` & `zh-Hans.lproj` in `ForgeCueMacOS_ForgeCueAppCore.bundle`).
///
/// Rust Core emits structured error, reason, state, and subject identifiers;
/// the native macOS layer resolves all user-facing copy here with cached bundles & locales.
public enum AppLanguage: String, CaseIterable, Sendable {
    case system = "system"
    case english = "en"
    case simplifiedChinese = "zh-Hans"

    private static let enLocale = Locale(identifier: "en")
    private static let zhHansLocale = Locale(identifier: "zh-Hans")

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

    public var locale: Locale {
        self == .simplifiedChinese ? Self.zhHansLocale : Self.enLocale
    }
}

public enum L10n {
    private struct StringCatalog: Decodable {
        struct Entry: Decodable {
            struct Localization: Decodable {
                struct Unit: Decodable { let value: String }
                let stringUnit: Unit?
            }
            let localizations: [String: Localization]?
        }
        let strings: [String: Entry]
    }

    private final class BundleToken {}

    /// Crash-proof resource bundle resolver for both `.app/Contents/Resources/` bundles
    /// (signed/distributed macOS apps) and `swift test` / CLI build directories.
    ///
    /// SwiftPM's auto-generated `Bundle.module` only inspects `Bundle.main.bundleURL` (the
    /// `.app` root, which breaks Apple code signing) and the hardcoded build-machine path,
    /// crashing with `fatalError` whenever a packaged `.app` runs on another machine.
    public static let resourceBundle: Bundle = {
        let bundleName = "ForgeCueMacOS_ForgeCueAppCore.bundle"
        let classBundle = Bundle(for: BundleToken.self)
        let candidates: [URL?] = [
            // 1. Standard signed/notarized macOS app bundle: ForgeCue.app/Contents/Resources/
            Bundle.main.resourceURL?.appendingPathComponent(bundleName),
            // 2. Direct binary / .app root fallback
            Bundle.main.bundleURL.appendingPathComponent(bundleName),
            // 3. XCTest / Swift Testing bundle resources & sibling build products dir
            classBundle.resourceURL?.appendingPathComponent(bundleName),
            classBundle.bundleURL.appendingPathComponent(bundleName),
            classBundle.bundleURL.deletingLastPathComponent().appendingPathComponent(bundleName),
            Bundle.main.bundleURL.deletingLastPathComponent().appendingPathComponent(bundleName),
        ]
        for candidate in candidates.compactMap({ $0 }) {
            if let bundle = Bundle(url: candidate) {
                return bundle
            }
        }
        if let loaded = Bundle.allBundles.first(where: { $0.bundleURL.lastPathComponent == bundleName }) {
            return loaded
        }
        return Bundle.main
    }()

    /// Cached per-language `.lproj` bundles so repeated UI renders avoid per-call filesystem hits.
    private static let languageBundles: [String: Bundle] = {
        var map: [String: Bundle] = [:]
        for code in ["en", "zh-Hans"] {
            if let path = resourceBundle.path(forResource: code, ofType: "lproj"),
               let bundle = Bundle(path: path)
            {
                map[code] = bundle
            }
        }
        return map
    }()

    private static let rawCatalog: [String: [String: String]] = {
        guard let url = resourceBundle.url(forResource: "Localizable", withExtension: "xcstrings"),
              let data = try? Data(contentsOf: url),
              let parsed = try? JSONDecoder().decode(StringCatalog.self, from: data)
        else {
            return [:]
        }
        var out: [String: [String: String]] = [:]
        for (key, entry) in parsed.strings {
            guard let locs = entry.localizations else { continue }
            var map: [String: String] = [:]
            for (lang, loc) in locs {
                if let val = loc.stringUnit?.value {
                    map[lang] = val
                }
            }
            out[key] = map
        }
        return out
    }()

    /// Resolve a localization key from compiled `.lproj` bundles (Xcode 26+/Swift 6.2+)
    /// with automatic fallback to `Localizable.xcstrings` JSON (SwiftPM 6.0 / Xcode 16).
    public static func t(_ key: String, language: AppLanguage = .english) -> String {
        let langCode = language == .simplifiedChinese ? "zh-Hans" : "en"
        if let langBundle = languageBundles[langCode] {
            let value = langBundle.localizedString(forKey: key, value: nil, table: "Localizable")
            if value != key {
                return value
            }
        }
        if let val = rawCatalog[key]?[langCode] ?? rawCatalog[key]?["en"] {
            return val
        }
        return NSLocalizedString(key, tableName: "Localizable", bundle: resourceBundle, comment: "")
    }

    public static func f(_ key: String, language: AppLanguage, _ args: CVarArg...) -> String {
        let format = t(key, language: language)
        return String(format: format, locale: language.locale, arguments: args)
    }

    /// Convert any Rust `FfiError` or Swift `Error` into clean, localized user-facing copy
    /// (never exposing raw `FfiError.Core(...)` Swift reflection dumps).
    public static func presentError(_ error: Error, language: AppLanguage) -> String {
        if let ffi = error as? FfiError {
            switch ffi {
            case .Core(let kind, let message, _, _, _):
                let upper = kind.uppercased()
                if upper == "VALIDATION" || upper == "CONFIG_INVALID" {
                    let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
                    return trimmed.isEmpty ? errorDescription(upper, language: language) : trimmed
                }
                return errorDescription(upper, language: language)
            case .InvalidInput(let message):
                let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
                return trimmed.isEmpty ? errorDescription("VALIDATION", language: language) : trimmed
            case .Cancelled:
                return errorDescription("CANCELLED", language: language)
            case .NotRunning:
                return errorDescription("NOT_RUNNING", language: language)
            }
        }
        return error.localizedDescription
    }

    public static func reasonTitle(_ code: String, language: AppLanguage) -> String {
        let key = "reason.\(code)"
        let val = t(key, language: language)
        return val == key ? t("reason.other", language: language) : val
    }

    public static func errorTitle(_ kind: String, language: AppLanguage) -> String {
        let key = "error.\(kind.lowercased()).title"
        let val = t(key, language: language)
        return val == key ? t("error.unknown.title", language: language) : val
    }

    public static func errorDescription(_ kind: String, language: AppLanguage) -> String {
        let key = "error.\(kind.lowercased()).desc"
        let val = t(key, language: language)
        return val == key ? t("error.unknown.desc", language: language) : val
    }

    public static func subjectTypeLabel(_ type: String, language: AppLanguage) -> String {
        let key = "subject.\(type)"
        let val = t(key, language: language)
        return val == key ? t("subject.Other", language: language) : val
    }

    public static func stateLabel(_ state: String, language: AppLanguage) -> String {
        let normalized: String
        switch state.lowercased() {
        case "notplanned": normalized = "not_planned"
        case "mergequeue": normalized = "merge_queue"
        case let other: normalized = other
        }
        let key = "state.\(normalized)"
        let val = t(key, language: language)
        return val == key ? t("state.other", language: language) : val
    }

    public static func issueStatusLabel(_ status: String, language: AppLanguage) -> String {
        let normalized: String
        switch status.lowercased() {
        case "inprogress": normalized = "in_progress"
        case "inreview": normalized = "in_review"
        case "notplanned": normalized = "not_planned"
        case let other: normalized = other
        }
        let key = "issue_status.\(normalized)"
        let val = t(key, language: language)
        return val == key ? t("issue_status.other", language: language) : val
    }

    public static func issueFieldLabel(_ name: String, language: AppLanguage) -> String {
        let normalized = name
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased()
            .replacingOccurrences(of: " ", with: "_")
        let key = "detail.field.\(normalized)"
        let val = t(key, language: language)
        return val == key ? name : val
    }

    public static func issueFieldValue(name: String, value: String, language: AppLanguage) -> String {
        let fieldKey = name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let valKey = value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if fieldKey == "level" || fieldKey == "severity" {
            let key = "detail.severity.\(valKey)"
            let localized = t(key, language: language)
            if localized != key {
                return localized
            }
        }
        if fieldKey == "priority" {
            let key = "urgency.\(valKey)"
            let localized = t(key, language: language)
            if localized != key {
                return localized
            }
        }
        return value
    }

    public static func userTypeLabel(_ kind: String, language: AppLanguage) -> String {
        let key = "user_type.\(kind.lowercased())"
        let val = t(key, language: language)
        return val == key ? t("user_type.other", language: language) : val
    }

    public static func reviewRequestLabel(_ kind: String, language: AppLanguage) -> String {
        let key = "review_request.\(kind.lowercased())"
        let val = t(key, language: language)
        return val == key ? t("review_request.other", language: language) : val
    }

    public static func reviewStateLabel(_ state: String, language: AppLanguage) -> String {
        let key = "review.\(state.lowercased())"
        let val = t(key, language: language)
        return val == key ? state.replacingOccurrences(of: "_", with: " ").capitalized : val
    }

    public static func sourceCategoryTitle(_ category: String, language: AppLanguage) -> String {
        let key = "source_category.\(category.lowercased())"
        let val = t(key, language: language)
        return val == key ? category.replacingOccurrences(of: "_", with: " ").capitalized : val
    }

    public static func urgencyLabel(_ urgency: String, language: AppLanguage) -> String {
        let key = "urgency.\(urgency.lowercased())"
        let val = t(key, language: language)
        return val == key ? urgency.capitalized : val
    }

    public static func containerKindLabel(_ kind: String, language: AppLanguage) -> String {
        let key = "container.\(kind.lowercased())"
        let val = t(key, language: language)
        return val == key ? t("detail.repository", language: language) : val
    }

    public static func authMethodLabel(_ slug: String, language: AppLanguage) -> String {
        let key = "auth_method.\(slug.lowercased())"
        let val = t(key, language: language)
        return val == key ? slug : val
    }

    public static func doneActionLabel(
        doneSemantics: String?,
        short: Bool = false,
        language: AppLanguage
    ) -> String {
        switch doneSemantics {
        case "delete_remote":
            return t(short ? "action.delete_short" : "action.delete_remote", language: language)
        case "local_dismiss":
            return t(short ? "action.dismiss_short" : "action.dismiss_item", language: language)
        default:
            return t(short ? "action.done" : "action.mark_done", language: language)
        }
    }

    public static func doneActionSymbol(doneSemantics: String?) -> String {
        switch doneSemantics {
        case "delete_remote": return "trash"
        case "local_dismiss": return "checkmark.circle"
        default: return "checkmark"
        }
    }

    public static func plural(_ baseKey: String, count: Int, language: AppLanguage) -> String {
        let key = count == 1 ? "\(baseKey)_one" : baseKey
        return f(key, language: language, count)
    }
}
