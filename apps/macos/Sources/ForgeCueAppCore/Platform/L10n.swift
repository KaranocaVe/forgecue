import ForgeCueFFI
import Foundation

/// Runtime-switchable localization helper backed by Apple's Xcode String Catalog
/// (`Localizable.xcstrings` -> compiled `<lang>.lproj` tables in `ForgeCueMacOS_ForgeCueAppCore.bundle`).
///
/// Rust Core emits structured error, reason, state, and subject identifiers, and owns the
/// canonical supported-language list and BCP-47/POSIX locale resolution rules; the native
/// macOS layer resolves all user-facing copy here with cached bundles, locales, and CLDR plurals.
public enum AppLanguage: String, CaseIterable, Sendable {
    case system = "system"
    case english = "en"
    case simplifiedChinese = "zh-Hans"
    case traditionalChinese = "zh-Hant"
    case japanese = "ja"
    case korean = "ko"
    case german = "de"
    case french = "fr"
    case spanish = "es"
    case portugueseBrazil = "pt-BR"
    case russian = "ru"
    case italian = "it"
    case polish = "pl"

    /// All 12 concrete UI languages (excluding `.system`) in canonical display order.
    public static let localizedCases: [AppLanguage] = [
        .english,
        .simplifiedChinese,
        .traditionalChinese,
        .japanese,
        .korean,
        .german,
        .french,
        .spanish,
        .portugueseBrazil,
        .russian,
        .italian,
        .polish,
    ]

    private static let cachedLocales: [AppLanguage: Locale] = {
        var map: [AppLanguage: Locale] = [:]
        map.reserveCapacity(localizedCases.count)
        for lang in localizedCases {
            map[lang] = Locale(identifier: lang.rawValue)
        }
        return map
    }()

    /// Canonical supported language descriptors (including native autonyms) sourced directly from Rust Core.
    public static var supportedLanguages: [FfiLanguageDescriptor] {
        ForgeCueFFI.supportedLanguages()
    }

    /// Resolve an optional UI language preference against ordered OS locale tags via Rust Core.
    public static func resolveEffective(
        preference: String?,
        systemLocales: [String] = Locale.preferredLanguages
    ) -> AppLanguage {
        let code = ForgeCueFFI.resolveLanguage(preference: preference, systemLocales: systemLocales)
        return AppLanguage(rawValue: code) ?? .english
    }

    /// Canonical BCP-47 language code for resource lookup (`.system` falls back to `"en"`).
    public var languageCode: String {
        self == .system ? AppLanguage.english.rawValue : rawValue
    }

    public var locale: Locale {
        Self.cachedLocales[self] ?? Self.cachedLocales[.english] ?? Locale(identifier: "en")
    }
}

public enum L10n {
    public enum PluralCategory: String, Sendable {
        case zero
        case one
        case few
        case many
        case other
    }

    private struct StringCatalog: Decodable {
        struct Entry: Decodable {
            struct Unit: Decodable { let value: String }
            struct PluralLeaf: Decodable { let stringUnit: Unit? }
            struct Variations: Decodable { let plural: [String: PluralLeaf]? }
            struct Substitution: Decodable {
                let argNum: Int?
                let formatSpecifier: String?
                let variations: Variations?
            }
            struct Localization: Decodable {
                let stringUnit: Unit?
                let variations: Variations?
                let substitutions: [String: Substitution]?
            }
            let localizations: [String: Localization]?
        }
        let strings: [String: Entry]
    }

    private struct CatalogSubstitution: Sendable {
        let argNum: Int
        let formatSpecifier: String
        let pluralForms: [String: String]
    }

    private struct CatalogValue: Sendable {
        let value: String?
        let pluralForms: [String: String]?
        let substitutions: [String: CatalogSubstitution]?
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

    /// Cached per-language `.lproj` bundles across all 12 languages so repeated UI renders
    /// avoid per-call filesystem hits.
    private static let languageBundles: [String: Bundle] = {
        var map: [String: Bundle] = [:]
        for lang in AppLanguage.localizedCases {
            let code = lang.rawValue
            if let path = resourceBundle.path(forResource: code, ofType: "lproj"),
               let bundle = Bundle(path: path)
            {
                map[code] = bundle
            }
        }
        return map
    }()

    private static let rawCatalog: [String: [String: CatalogValue]] = {
        guard let url = resourceBundle.url(forResource: "Localizable", withExtension: "xcstrings"),
              let data = try? Data(contentsOf: url),
              let parsed = try? JSONDecoder().decode(StringCatalog.self, from: data)
        else {
            return [:]
        }
        var out: [String: [String: CatalogValue]] = [:]
        out.reserveCapacity(parsed.strings.count)
        for (key, entry) in parsed.strings {
            guard let locs = entry.localizations else { continue }
            var map: [String: CatalogValue] = [:]
            for (lang, loc) in locs {
                let pluralForms: [String: String]? = loc.variations?.plural.flatMap { rawPlural in
                    var forms: [String: String] = [:]
                    for (cat, leaf) in rawPlural {
                        if let val = leaf.stringUnit?.value {
                            forms[cat] = val
                        }
                    }
                    return forms.isEmpty ? nil : forms
                }
                let substitutions: [String: CatalogSubstitution]? = loc.substitutions.flatMap { rawSubs in
                    var subs: [String: CatalogSubstitution] = [:]
                    for (name, sub) in rawSubs {
                        var forms: [String: String] = [:]
                        if let rawPlural = sub.variations?.plural {
                            for (cat, leaf) in rawPlural {
                                if let val = leaf.stringUnit?.value {
                                    forms[cat] = val
                                }
                            }
                        }
                        if !forms.isEmpty {
                            subs[name] = CatalogSubstitution(
                                argNum: sub.argNum ?? 1,
                                formatSpecifier: sub.formatSpecifier ?? "d",
                                pluralForms: forms
                            )
                        }
                    }
                    return subs.isEmpty ? nil : subs
                }
                if loc.stringUnit != nil || pluralForms != nil || substitutions != nil {
                    map[lang] = CatalogValue(
                        value: loc.stringUnit?.value,
                        pluralForms: pluralForms,
                        substitutions: substitutions
                    )
                }
            }
            out[key] = map
        }
        return out
    }()

    /// CLDR cardinal plural category delegated directly to Rust Core (`ffiPluralCategory`).
    public static func pluralCategory(for count: Int, language: AppLanguage) -> PluralCategory {
        let magnitude: UInt64 = count == Int.min
            ? UInt64(Int.max) + 1
            : UInt64(abs(count))
        let raw = ffiPluralCategory(languageCode: language.languageCode, count: magnitude)
        return PluralCategory(rawValue: raw) ?? .other
    }

    private static func extractInt(_ arg: CVarArg) -> Int? {
        switch arg {
        case let v as Int: return v
        case let v as Int64: return Int(clamping: v)
        case let v as Int32: return Int(v)
        case let v as UInt: return Int(clamping: v)
        case let v as UInt64: return Int(clamping: v)
        case let v as UInt32: return Int(v)
        case let v as NSNumber: return v.intValue
        default: return nil
        }
    }

    private static func selectPluralForm(_ forms: [String: String], count: Int, language: AppLanguage) -> String? {
        let category = pluralCategory(for: count, language: language).rawValue
        return forms[category] ?? forms[PluralCategory.other.rawValue] ?? forms.values.first
    }

    /// Resolve a localization key from compiled `.lproj` bundles (Xcode 26+/Swift 6.2+)
    /// with automatic fallback to `Localizable.xcstrings` JSON (SwiftPM 6.0 / Xcode 16).
    public static func t(_ key: String, language: AppLanguage = .english) -> String {
        let langCode = language.languageCode
        if let langBundle = languageBundles[langCode] {
            let value = langBundle.localizedString(forKey: key, value: nil, table: "Localizable")
            if value != key {
                return value
            }
        }
        if let entry = rawCatalog[key]?[langCode] ?? rawCatalog[key]?["en"] {
            if let val = entry.value {
                return val
            }
            if let forms = entry.pluralForms,
               let fallback = forms[PluralCategory.other.rawValue] ?? forms.values.first
            {
                return fallback
            }
        }
        return NSLocalizedString(key, tableName: "Localizable", bundle: resourceBundle, comment: "")
    }

    public static func f(_ key: String, language: AppLanguage, _ args: CVarArg...) -> String {
        format(key, language: language, arguments: args)
    }

    private static func format(_ key: String, language: AppLanguage, arguments: [CVarArg]) -> String {
        let langCode = language.languageCode
        if let langBundle = languageBundles[langCode] {
            let template = langBundle.localizedString(forKey: key, value: nil, table: "Localizable")
            if template != key {
                return String(format: template, locale: language.locale, arguments: arguments)
            }
        }
        if let entry = rawCatalog[key]?[langCode] ?? rawCatalog[key]?["en"] {
            if let substitutions = entry.substitutions, var template = entry.value {
                for (name, sub) in substitutions {
                    let argIndex = sub.argNum - 1
                    let count = (argIndex >= 0 && argIndex < arguments.count)
                        ? (extractInt(arguments[argIndex]) ?? 0)
                        : 0
                    if let selected = selectPluralForm(sub.pluralForms, count: count, language: language) {
                        let expanded = selected.replacingOccurrences(
                            of: "%arg",
                            with: "%\(sub.argNum)$\(sub.formatSpecifier)"
                        )
                        template = template.replacingOccurrences(of: "%\(sub.argNum)$#@\(name)@", with: expanded)
                        template = template.replacingOccurrences(of: "%#@\(name)@", with: expanded)
                    }
                }
                return String(format: template, locale: language.locale, arguments: arguments)
            }
            if let forms = entry.pluralForms {
                let count = arguments.compactMap(extractInt).first ?? 0
                if let template = selectPluralForm(forms, count: count, language: language) {
                    return String(format: template, locale: language.locale, arguments: arguments)
                }
            }
            if let val = entry.value {
                return String(format: val, locale: language.locale, arguments: arguments)
            }
        }
        let fallback = NSLocalizedString(key, tableName: "Localizable", bundle: resourceBundle, comment: "")
        return String(format: fallback, locale: language.locale, arguments: arguments)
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

    /// Context-aware error presentation for account enrollment (`AddAccountSheet`), avoiding
    /// misleading "re-authenticate in Settings" copy when a new PAT, Client ID, or Device Flow expires.
    public static func presentEnrollmentError(_ error: Error, language: AppLanguage) -> String {
        if let ffi = error as? FfiError {
            switch ffi {
            case .Core(let kind, let message, _, _, _):
                let upper = kind.uppercased()
                let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
                let lower = trimmed.lowercased()
                if upper == "BAD_CREDENTIALS" {
                    if lower.contains("expired") || lower.contains("timed out") {
                        return t("login.error.device_expired", language: language)
                    }
                    if lower.contains("access_denied") || lower.contains("denied") {
                        return t("login.error.device_denied", language: language)
                    }
                    return t("login.error.invalid_credentials", language: language)
                }
                if upper == "NOT_FOUND" {
                    return t("login.error.endpoint_not_found", language: language)
                }
                if upper == "VALIDATION" || upper == "CONFIG_INVALID" {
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
        capabilities: FfiCapabilities?,
        short: Bool = false,
        language: AppLanguage
    ) -> String {
        if capabilities?.isDestructiveDone == true {
            return t(short ? "action.delete_short" : "action.delete_remote", language: language)
        }
        if capabilities?.doneSemantics == "local_dismiss" {
            return t(short ? "action.dismiss_short" : "action.dismiss_item", language: language)
        }
        return t(short ? "action.done" : "action.mark_done", language: language)
    }

    public static func doneActionSymbol(capabilities: FfiCapabilities?) -> String {
        if capabilities?.isDestructiveDone == true {
            return "trash"
        }
        if capabilities?.doneSemantics == "local_dismiss" {
            return "checkmark.circle"
        }
        return "checkmark"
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

    public static func doneActionLabel(
        eligibility: FfiActionEligibility,
        short: Bool = false,
        language: AppLanguage
    ) -> String {
        doneActionLabel(doneSemantics: eligibility.doneSemantics, short: short, language: language)
    }

    public static func doneActionSymbol(eligibility: FfiActionEligibility) -> String {
        doneActionSymbol(doneSemantics: eligibility.doneSemantics)
    }

    public static func doneActionTooltip(
        eligibility: FfiActionEligibility,
        language: AppLanguage
    ) -> String {
        if eligibility.isDestructiveDone {
            return t("tooltip.delete_remote", language: language)
        }
        if eligibility.doneSemantics == "local_dismiss" {
            return t("tooltip.dismiss_item", language: language)
        }
        return t("tooltip.mark_done", language: language)
    }

    public static func doneActionTooltip(
        capabilities: FfiCapabilities?,
        language: AppLanguage
    ) -> String {
        if capabilities?.isDestructiveDone == true {
            return t("tooltip.delete_remote", language: language)
        }
        if capabilities?.doneSemantics == "local_dismiss" {
            return t("tooltip.dismiss_item", language: language)
        }
        return t("tooltip.mark_done", language: language)
    }

    public static func groupDoneActionTooltip(
        capabilities: FfiCapabilities?,
        language: AppLanguage
    ) -> String {
        if capabilities?.doneSemantics == "local_dismiss" {
            return t("tooltip.mark_group_dismiss", language: language)
        }
        return t("tooltip.mark_group_done", language: language)
    }

    /// Unified semantic summary for single or multi-selection Done/Dismiss/Delete UI controls,
    /// delegating classification directly to Rust Core (`ffiClassifyBatchDone`) + `notification.eligibility`.
    public struct BatchDonePresentation: Equatable, Sendable {
        public let eligibleCount: Int
        public let safeCount: Int
        public let dismissCount: Int
        public let archiveCount: Int
        public let destructiveCount: Int
        public let distinctDestructiveAccounts: Int
        public let dominantSemantics: String
        public let requiresConfirmation: Bool
        public let label: String
        public let symbolName: String
        public let tooltip: String
        public let isDestructive: Bool
        public let isMixedDestructive: Bool
    }

    public static func batchDonePresentation(
        items: [FfiNotification],
        language: AppLanguage
    ) -> BatchDonePresentation {
        let summary = ffiClassifyBatchDone(
            items: items.map { FfiBatchDoneItem(accountId: $0.accountId, eligibility: $0.eligibility) }
        )
        let eligibleCount = Int(summary.eligibleCount)
        let safeCount = Int(summary.safeCount)
        let destructiveCount = Int(summary.destructiveCount)
        let distinctDestructiveAccounts = Int(summary.distinctDestructiveAccounts)
        let dismissCount = items.reduce(into: 0) { count, item in
            if item.eligibility.canMarkDone
                && !item.eligibility.isDestructiveDone
                && item.eligibility.doneSemantics == "local_dismiss"
            {
                count += 1
            }
        }
        let archiveCount = max(0, safeCount - dismissCount)

        if eligibleCount == 0 {
            return BatchDonePresentation(
                eligibleCount: 0,
                safeCount: 0,
                dismissCount: 0,
                archiveCount: 0,
                destructiveCount: 0,
                distinctDestructiveAccounts: 0,
                dominantSemantics: summary.dominantSemantics,
                requiresConfirmation: false,
                label: t("action.mark_done", language: language),
                symbolName: "checkmark",
                tooltip: t("tooltip.mark_done", language: language),
                isDestructive: false,
                isMixedDestructive: false
            )
        }

        if summary.dominantSemantics == "delete_remote" {
            let label = eligibleCount > 1
                ? plural("action.delete_remote_count", count: eligibleCount, language: language)
                : t("action.delete_remote", language: language)
            return BatchDonePresentation(
                eligibleCount: eligibleCount,
                safeCount: safeCount,
                dismissCount: dismissCount,
                archiveCount: archiveCount,
                destructiveCount: destructiveCount,
                distinctDestructiveAccounts: distinctDestructiveAccounts,
                dominantSemantics: summary.dominantSemantics,
                requiresConfirmation: summary.requiresConfirmation,
                label: label,
                symbolName: "trash",
                tooltip: t("tooltip.delete_remote", language: language),
                isDestructive: true,
                isMixedDestructive: false
            )
        }

        if summary.dominantSemantics == "local_dismiss" {
            let label = eligibleCount > 1
                ? plural("action.dismiss_count", count: eligibleCount, language: language)
                : t("action.dismiss_item", language: language)
            return BatchDonePresentation(
                eligibleCount: eligibleCount,
                safeCount: safeCount,
                dismissCount: dismissCount,
                archiveCount: archiveCount,
                destructiveCount: destructiveCount,
                distinctDestructiveAccounts: distinctDestructiveAccounts,
                dominantSemantics: summary.dominantSemantics,
                requiresConfirmation: summary.requiresConfirmation,
                label: label,
                symbolName: "checkmark.circle",
                tooltip: t("tooltip.dismiss_item", language: language),
                isDestructive: false,
                isMixedDestructive: false
            )
        }

        if summary.isMixedDestructive {
            let label = plural("action.mark_done_count", count: eligibleCount, language: language)
            return BatchDonePresentation(
                eligibleCount: eligibleCount,
                safeCount: safeCount,
                dismissCount: dismissCount,
                archiveCount: archiveCount,
                destructiveCount: destructiveCount,
                distinctDestructiveAccounts: distinctDestructiveAccounts,
                dominantSemantics: summary.dominantSemantics,
                requiresConfirmation: summary.requiresConfirmation,
                label: label,
                symbolName: "checkmark",
                tooltip: t("tooltip.mark_done_mixed", language: language),
                isDestructive: true,
                isMixedDestructive: true
            )
        }

        let label = eligibleCount > 1
            ? plural("action.mark_done_count", count: eligibleCount, language: language)
            : t("action.mark_done", language: language)
        return BatchDonePresentation(
            eligibleCount: eligibleCount,
            safeCount: safeCount,
            dismissCount: dismissCount,
            archiveCount: archiveCount,
            destructiveCount: destructiveCount,
            distinctDestructiveAccounts: distinctDestructiveAccounts,
            dominantSemantics: summary.dominantSemantics,
            requiresConfirmation: summary.requiresConfirmation,
            label: label,
            symbolName: "checkmark",
            tooltip: t("tooltip.mark_done", language: language),
            isDestructive: false,
            isMixedDestructive: false
        )
    }

    /// Backwards-compatible overload delegating directly to `batchDonePresentation(items:language:)`.
    public static func batchDonePresentation(
        items: [FfiNotification],
        accountFor _: (String) -> FfiAccount?,
        language: AppLanguage
    ) -> BatchDonePresentation {
        batchDonePresentation(items: items, language: language)
    }

    /// Format a pluralized localization key using Apple-native `variations.plural`
    /// (compiled `.stringsdict` or `Localizable.xcstrings` JSON fallback with exact CLDR rules),
    /// with seamless fallback to legacy `"\(baseKey)_one"` / `baseKey` entries.
    public static func plural(_ baseKey: String, count: Int, language: AppLanguage) -> String {
        let langCode = language.languageCode
        if let langBundle = languageBundles[langCode] {
            let baseVal = langBundle.localizedString(forKey: baseKey, value: nil, table: "Localizable")
            if baseVal != baseKey {
                if baseVal.contains("#@") {
                    return String(format: baseVal, locale: language.locale, arguments: [count])
                }
                if pluralCategory(for: count, language: language) == .one {
                    let oneKey = "\(baseKey)_one"
                    let oneVal = langBundle.localizedString(forKey: oneKey, value: nil, table: "Localizable")
                    if oneVal != oneKey {
                        return String(format: oneVal, locale: language.locale, arguments: [count])
                    }
                }
                return String(format: baseVal, locale: language.locale, arguments: [count])
            }
        }
        if let entry = rawCatalog[baseKey]?[langCode] ?? rawCatalog[baseKey]?["en"],
           entry.pluralForms != nil || entry.substitutions != nil
        {
            return format(baseKey, language: language, arguments: [count])
        }
        if pluralCategory(for: count, language: language) == .one {
            let oneKey = "\(baseKey)_one"
            if rawCatalog[oneKey]?[langCode] != nil || rawCatalog[oneKey]?["en"] != nil {
                return format(oneKey, language: language, arguments: [count])
            }
        }
        return format(baseKey, language: language, arguments: [count])
    }
}
