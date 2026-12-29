import ForgeCueFFI
import Foundation

/// Resilient, lossless Swift `Codable` mirror of Rust Core's `ForgeCueConfig` JSON document.
///
/// Rust Core remains the sole validator, migrator, and owner of `config.json`.
/// Every struct uses `decodeIfPresent` with exact Rust defaults, and mutations generate minimal
/// RFC 7396 JSON Merge Patches via `mergePatchJson(from:to:)` so unknown forward-compatible keys
/// in `config.json` are NEVER overwritten or dropped.
public struct AppConfigModel: Codable, Equatable, Sendable {
    public var schema: String?
    public var schemaVersion: UInt32
    public var settings: CrossPlatformSettingsModel
    public var ui: UiPreferencesModel
    public var platform: PlatformSettingsModel
    public var filters: PortableFiltersModel

    enum CodingKeys: String, CodingKey {
        case schema = "$schema"
        case schemaVersion
        case settings
        case ui
        case platform
        case filters
    }

    public init(
        schema: String? = nil,
        schemaVersion: UInt32 = 1,
        settings: CrossPlatformSettingsModel = .init(),
        ui: UiPreferencesModel = .init(),
        platform: PlatformSettingsModel = .init(),
        filters: PortableFiltersModel = .init()
    ) {
        self.schema = schema
        self.schemaVersion = schemaVersion
        self.settings = settings
        self.ui = ui
        self.platform = platform
        self.filters = filters
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.schema = try c.decodeIfPresent(String.self, forKey: .schema)
        self.schemaVersion = try c.decodeIfPresent(UInt32.self, forKey: .schemaVersion) ?? 1
        self.settings = try c.decodeIfPresent(CrossPlatformSettingsModel.self, forKey: .settings) ?? .init()
        self.ui = try c.decodeIfPresent(UiPreferencesModel.self, forKey: .ui) ?? .init()
        self.platform = try c.decodeIfPresent(PlatformSettingsModel.self, forKey: .platform) ?? .init()
        self.filters = try c.decodeIfPresent(PortableFiltersModel.self, forKey: .filters) ?? .init()
    }

    public static func decode(from json: String) -> AppConfigModel {
        guard let data = json.data(using: .utf8),
              let decoded = try? JSONDecoder().decode(AppConfigModel.self, from: data)
        else {
            return AppConfigModel()
        }
        return decoded
    }

    public func encodePretty() -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        guard let data = try? encoder.encode(self),
              let str = String(data: data, encoding: .utf8)
        else {
            return "{}"
        }
        return str
    }

    /// Computes a minimal RFC 7396 JSON Merge Patch containing ONLY fields changed between
    /// `previous` and `next`. Unchanged fields and unknown forward-compatible keys in `config.json`
    /// are omitted so Rust Core's `patchConfigJson` preserves them untouched.
    /// Returns `nil` when `previous == next`.
    public static func mergePatchJson(from previous: AppConfigModel, to next: AppConfigModel) -> String? {
        var root: [String: Any] = [:]

        if previous.schema != next.schema {
            root["$schema"] = next.schema ?? NSNull()
        }
        if previous.schemaVersion != next.schemaVersion {
            root["schemaVersion"] = next.schemaVersion
        }

        let settingsPatch = previous.settings.diffObject(to: next.settings)
        if !settingsPatch.isEmpty {
            root["settings"] = settingsPatch
        }

        let uiPatch = previous.ui.diffObject(to: next.ui)
        if !uiPatch.isEmpty {
            root["ui"] = uiPatch
        }

        let platformPatch = previous.platform.diffObject(to: next.platform)
        if !platformPatch.isEmpty {
            root["platform"] = platformPatch
        }

        let filtersPatch = previous.filters.diffObject(to: next.filters)
        if !filtersPatch.isEmpty {
            root["filters"] = filtersPatch
        }

        guard !root.isEmpty,
              let data = try? JSONSerialization.data(withJSONObject: root, options: [.sortedKeys]),
              let json = String(data: data, encoding: .utf8)
        else {
            return nil
        }
        return json
    }
}

public struct CrossPlatformSettingsModel: Codable, Equatable, Sendable {
    public var fetchIntervalMs: UInt64 = 60_000
    public var fetchAllNotifications: Bool = true
    public var detailedNotifications: Bool = true
    public var participating: Bool = false
    public var fetchReadNotifications: Bool = false
    public var markAsDoneOnOpen: Bool = false
    public var markAsDoneOnUnsubscribe: Bool = false
    public var delayNotificationState: Bool = false
    public var maxConcurrentRequests: Int = 6
    public var maxPagesPerSync: UInt32 = 20

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        fetchIntervalMs = try c.decodeIfPresent(UInt64.self, forKey: .fetchIntervalMs) ?? 60_000
        fetchAllNotifications = try c.decodeIfPresent(Bool.self, forKey: .fetchAllNotifications) ?? true
        detailedNotifications = try c.decodeIfPresent(Bool.self, forKey: .detailedNotifications) ?? true
        participating = try c.decodeIfPresent(Bool.self, forKey: .participating) ?? false
        fetchReadNotifications = try c.decodeIfPresent(Bool.self, forKey: .fetchReadNotifications) ?? false
        markAsDoneOnOpen = try c.decodeIfPresent(Bool.self, forKey: .markAsDoneOnOpen) ?? false
        markAsDoneOnUnsubscribe = try c.decodeIfPresent(Bool.self, forKey: .markAsDoneOnUnsubscribe) ?? false
        delayNotificationState = try c.decodeIfPresent(Bool.self, forKey: .delayNotificationState) ?? false
        maxConcurrentRequests = try c.decodeIfPresent(Int.self, forKey: .maxConcurrentRequests) ?? 6
        maxPagesPerSync = try c.decodeIfPresent(UInt32.self, forKey: .maxPagesPerSync) ?? 20
    }

    func diffObject(to next: CrossPlatformSettingsModel) -> [String: Any] {
        var patch: [String: Any] = [:]
        if fetchIntervalMs != next.fetchIntervalMs { patch["fetchIntervalMs"] = next.fetchIntervalMs }
        if fetchAllNotifications != next.fetchAllNotifications { patch["fetchAllNotifications"] = next.fetchAllNotifications }
        if detailedNotifications != next.detailedNotifications { patch["detailedNotifications"] = next.detailedNotifications }
        if participating != next.participating { patch["participating"] = next.participating }
        if fetchReadNotifications != next.fetchReadNotifications { patch["fetchReadNotifications"] = next.fetchReadNotifications }
        if markAsDoneOnOpen != next.markAsDoneOnOpen { patch["markAsDoneOnOpen"] = next.markAsDoneOnOpen }
        if markAsDoneOnUnsubscribe != next.markAsDoneOnUnsubscribe { patch["markAsDoneOnUnsubscribe"] = next.markAsDoneOnUnsubscribe }
        if delayNotificationState != next.delayNotificationState { patch["delayNotificationState"] = next.delayNotificationState }
        if maxConcurrentRequests != next.maxConcurrentRequests { patch["maxConcurrentRequests"] = next.maxConcurrentRequests }
        if maxPagesPerSync != next.maxPagesPerSync { patch["maxPagesPerSync"] = next.maxPagesPerSync }
        return patch
    }
}

public struct UiPreferencesModel: Codable, Equatable, Sendable {
    public var language: String? = nil
    public var designLanguage: String = "glass"
    public var theme: String = "SYSTEM"
    public var increaseContrast: Bool = false
    public var showStatusIconColors: Bool = true
    public var zoomPercentage: Int = 100
    public var showAccountHeader: Bool = false
    public var wrapNotificationTitle: Bool = false
    public var groupBy: String = "REPOSITORY"
    public var stickyRepositoryHeaders: Bool = true
    public var showPills: Bool = true
    public var showNumber: Bool = true

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        language = try c.decodeIfPresent(String.self, forKey: .language)
        designLanguage = try c.decodeIfPresent(String.self, forKey: .designLanguage) ?? "glass"
        theme = try c.decodeIfPresent(String.self, forKey: .theme) ?? "SYSTEM"
        increaseContrast = try c.decodeIfPresent(Bool.self, forKey: .increaseContrast) ?? false
        showStatusIconColors = try c.decodeIfPresent(Bool.self, forKey: .showStatusIconColors) ?? true
        zoomPercentage = try c.decodeIfPresent(Int.self, forKey: .zoomPercentage) ?? 100
        showAccountHeader = try c.decodeIfPresent(Bool.self, forKey: .showAccountHeader) ?? false
        wrapNotificationTitle = try c.decodeIfPresent(Bool.self, forKey: .wrapNotificationTitle) ?? false
        groupBy = try c.decodeIfPresent(String.self, forKey: .groupBy) ?? "REPOSITORY"
        stickyRepositoryHeaders = try c.decodeIfPresent(Bool.self, forKey: .stickyRepositoryHeaders) ?? true
        showPills = try c.decodeIfPresent(Bool.self, forKey: .showPills) ?? true
        showNumber = try c.decodeIfPresent(Bool.self, forKey: .showNumber) ?? true
    }

    func diffObject(to next: UiPreferencesModel) -> [String: Any] {
        var patch: [String: Any] = [:]
        if language != next.language { patch["language"] = next.language ?? NSNull() }
        if designLanguage != next.designLanguage { patch["designLanguage"] = next.designLanguage }
        if theme != next.theme { patch["theme"] = next.theme }
        if increaseContrast != next.increaseContrast { patch["increaseContrast"] = next.increaseContrast }
        if showStatusIconColors != next.showStatusIconColors { patch["showStatusIconColors"] = next.showStatusIconColors }
        if zoomPercentage != next.zoomPercentage { patch["zoomPercentage"] = next.zoomPercentage }
        if showAccountHeader != next.showAccountHeader { patch["showAccountHeader"] = next.showAccountHeader }
        if wrapNotificationTitle != next.wrapNotificationTitle { patch["wrapNotificationTitle"] = next.wrapNotificationTitle }
        if groupBy != next.groupBy { patch["groupBy"] = next.groupBy }
        if stickyRepositoryHeaders != next.stickyRepositoryHeaders { patch["stickyRepositoryHeaders"] = next.stickyRepositoryHeaders }
        if showPills != next.showPills { patch["showPills"] = next.showPills }
        if showNumber != next.showNumber { patch["showNumber"] = next.showNumber }
        return patch
    }
}

public struct PlatformSettingsModel: Codable, Equatable, Sendable {
    public var showNotifications: Bool = true
    public var playSound: Bool = true
    public var notificationVolume: Int = 20
    public var showNotificationsCountInTray: Bool = true
    public var useUnreadActiveIcon: Bool = true
    public var trayIconAppearance: String = "auto"
    public var openLinks: String = "FOREGROUND"
    public var keyboardShortcut: Bool = false
    public var openShortcut: String = "CommandOrControl+Shift+Alt+G"
    public var keepWindowOnBlur: Bool = false
    public var automaticUpdates: String = "default"
    public var showUpdateNotifications: Bool = true

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        showNotifications = try c.decodeIfPresent(Bool.self, forKey: .showNotifications) ?? true
        playSound = try c.decodeIfPresent(Bool.self, forKey: .playSound) ?? true
        notificationVolume = try c.decodeIfPresent(Int.self, forKey: .notificationVolume) ?? 20
        showNotificationsCountInTray = try c.decodeIfPresent(Bool.self, forKey: .showNotificationsCountInTray) ?? true
        useUnreadActiveIcon = try c.decodeIfPresent(Bool.self, forKey: .useUnreadActiveIcon) ?? true
        trayIconAppearance = try c.decodeIfPresent(String.self, forKey: .trayIconAppearance) ?? "auto"
        openLinks = try c.decodeIfPresent(String.self, forKey: .openLinks) ?? "FOREGROUND"
        keyboardShortcut = try c.decodeIfPresent(Bool.self, forKey: .keyboardShortcut) ?? false
        openShortcut = try c.decodeIfPresent(String.self, forKey: .openShortcut) ?? "CommandOrControl+Shift+Alt+G"
        keepWindowOnBlur = try c.decodeIfPresent(Bool.self, forKey: .keepWindowOnBlur) ?? false
        automaticUpdates = try c.decodeIfPresent(String.self, forKey: .automaticUpdates) ?? "default"
        showUpdateNotifications = try c.decodeIfPresent(Bool.self, forKey: .showUpdateNotifications) ?? true
    }

    func diffObject(to next: PlatformSettingsModel) -> [String: Any] {
        var patch: [String: Any] = [:]
        if showNotifications != next.showNotifications { patch["showNotifications"] = next.showNotifications }
        if playSound != next.playSound { patch["playSound"] = next.playSound }
        if notificationVolume != next.notificationVolume { patch["notificationVolume"] = next.notificationVolume }
        if showNotificationsCountInTray != next.showNotificationsCountInTray { patch["showNotificationsCountInTray"] = next.showNotificationsCountInTray }
        if useUnreadActiveIcon != next.useUnreadActiveIcon { patch["useUnreadActiveIcon"] = next.useUnreadActiveIcon }
        if trayIconAppearance != next.trayIconAppearance { patch["trayIconAppearance"] = next.trayIconAppearance }
        if openLinks != next.openLinks { patch["openLinks"] = next.openLinks }
        if keyboardShortcut != next.keyboardShortcut { patch["keyboardShortcut"] = next.keyboardShortcut }
        if openShortcut != next.openShortcut { patch["openShortcut"] = next.openShortcut }
        if keepWindowOnBlur != next.keepWindowOnBlur { patch["keepWindowOnBlur"] = next.keepWindowOnBlur }
        if automaticUpdates != next.automaticUpdates { patch["automaticUpdates"] = next.automaticUpdates }
        if showUpdateNotifications != next.showUpdateNotifications { patch["showUpdateNotifications"] = next.showUpdateNotifications }
        return patch
    }
}

public struct PortableFiltersModel: Codable, Equatable, Hashable, Sendable {
    public var includeSearchTokens: [String] = []
    public var excludeSearchTokens: [String] = []
    public var userTypes: [String] = []
    public var subjectTypes: [String] = []
    public var states: [String] = []
    public var issueStatuses: [String] = []
    public var reasons: [String] = []
    public var reviewRequestTypes: [String] = []
    public var forges: [String] = []
    public var sourceCategories: [String] = []
    public var urgencies: [String] = []
    public var hideBots: Bool = false

    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        includeSearchTokens = try c.decodeIfPresent([String].self, forKey: .includeSearchTokens) ?? []
        excludeSearchTokens = try c.decodeIfPresent([String].self, forKey: .excludeSearchTokens) ?? []
        userTypes = try c.decodeIfPresent([String].self, forKey: .userTypes) ?? []
        subjectTypes = try c.decodeIfPresent([String].self, forKey: .subjectTypes) ?? []
        states = try c.decodeIfPresent([String].self, forKey: .states) ?? []
        issueStatuses = try c.decodeIfPresent([String].self, forKey: .issueStatuses) ?? []
        reasons = try c.decodeIfPresent([String].self, forKey: .reasons) ?? []
        reviewRequestTypes = try c.decodeIfPresent([String].self, forKey: .reviewRequestTypes) ?? []
        forges = try c.decodeIfPresent([String].self, forKey: .forges) ?? []
        sourceCategories = try c.decodeIfPresent([String].self, forKey: .sourceCategories) ?? []
        urgencies = try c.decodeIfPresent([String].self, forKey: .urgencies) ?? []
        hideBots = try c.decodeIfPresent(Bool.self, forKey: .hideBots) ?? false
    }

    func diffObject(to next: PortableFiltersModel) -> [String: Any] {
        var patch: [String: Any] = [:]
        if includeSearchTokens != next.includeSearchTokens { patch["includeSearchTokens"] = next.includeSearchTokens }
        if excludeSearchTokens != next.excludeSearchTokens { patch["excludeSearchTokens"] = next.excludeSearchTokens }
        if userTypes != next.userTypes { patch["userTypes"] = next.userTypes }
        if subjectTypes != next.subjectTypes { patch["subjectTypes"] = next.subjectTypes }
        if states != next.states { patch["states"] = next.states }
        if issueStatuses != next.issueStatuses { patch["issueStatuses"] = next.issueStatuses }
        if reasons != next.reasons { patch["reasons"] = next.reasons }
        if reviewRequestTypes != next.reviewRequestTypes { patch["reviewRequestTypes"] = next.reviewRequestTypes }
        if forges != next.forges { patch["forges"] = next.forges }
        if sourceCategories != next.sourceCategories { patch["sourceCategories"] = next.sourceCategories }
        if urgencies != next.urgencies { patch["urgencies"] = next.urgencies }
        if hideBots != next.hideBots { patch["hideBots"] = next.hideBots }
        return patch
    }

    public var activeCount: Int {
        includeSearchTokens.count
            + excludeSearchTokens.count
            + userTypes.count
            + subjectTypes.count
            + states.count
            + issueStatuses.count
            + reasons.count
            + reviewRequestTypes.count
            + forges.count
            + sourceCategories.count
            + urgencies.count
            + (hideBots ? 1 : 0)
    }

    public var hasActivePortableFilters: Bool {
        activeCount > 0
    }
}

/// Core-computed facet counts constructed directly from typed `FfiFacetCounts` (zero JSON overhead)
/// or decoded from JSON for unit tests.
public struct FacetCountsModel: Codable, Equatable, Sendable {
    public var subjectTypes: [String: Int]
    public var reasons: [String: Int]
    public var userTypes: [String: Int]
    public var states: [String: Int]
    public var issueStatuses: [String: Int]
    public var reviewRequestTypes: [String: Int]
    public var accounts: [String: Int]
    public var categories: [String: Int]
    public var forges: [String: Int]
    public var sourceCategories: [String: Int]
    public var urgencies: [String: Int]

    public init(
        subjectTypes: [String: Int] = [:],
        reasons: [String: Int] = [:],
        userTypes: [String: Int] = [:],
        states: [String: Int] = [:],
        issueStatuses: [String: Int] = [:],
        reviewRequestTypes: [String: Int] = [:],
        accounts: [String: Int] = [:],
        categories: [String: Int] = [:],
        forges: [String: Int] = [:],
        sourceCategories: [String: Int] = [:],
        urgencies: [String: Int] = [:]
    ) {
        self.subjectTypes = subjectTypes
        self.reasons = reasons
        self.userTypes = userTypes
        self.states = states
        self.issueStatuses = issueStatuses
        self.reviewRequestTypes = reviewRequestTypes
        self.accounts = accounts
        self.categories = categories
        self.forges = forges
        self.sourceCategories = sourceCategories
        self.urgencies = urgencies
    }

    public init(ffi: FfiFacetCounts) {
        self.subjectTypes = Dictionary(uniqueKeysWithValues: ffi.subjectTypes.map { ($0.key, Int($0.count)) })
        self.reasons = Dictionary(uniqueKeysWithValues: ffi.reasons.map { ($0.key, Int($0.count)) })
        self.userTypes = Dictionary(uniqueKeysWithValues: ffi.userTypes.map { ($0.key, Int($0.count)) })
        self.states = Dictionary(uniqueKeysWithValues: ffi.states.map { ($0.key, Int($0.count)) })
        self.issueStatuses = Dictionary(uniqueKeysWithValues: ffi.issueStatuses.map { ($0.key, Int($0.count)) })
        self.reviewRequestTypes = Dictionary(uniqueKeysWithValues: ffi.reviewRequestTypes.map { ($0.key, Int($0.count)) })
        self.accounts = Dictionary(uniqueKeysWithValues: ffi.accounts.map { ($0.key, Int($0.count)) })
        self.categories = Dictionary(uniqueKeysWithValues: ffi.categories.map { ($0.key, Int($0.count)) })
        self.forges = Dictionary(uniqueKeysWithValues: ffi.forges.map { ($0.key, Int($0.count)) })
        self.sourceCategories = Dictionary(uniqueKeysWithValues: ffi.sourceCategories.map { ($0.key, Int($0.count)) })
        self.urgencies = Dictionary(uniqueKeysWithValues: ffi.urgencies.map { ($0.key, Int($0.count)) })
    }

    enum CodingKeys: String, CodingKey {
        case subjectTypes = "subject_types"
        case reasons
        case userTypes = "user_types"
        case states
        case issueStatuses = "issue_statuses"
        case reviewRequestTypes = "review_request_types"
        case accounts
        case categories
        case forges
        case sourceCategories = "source_categories"
        case urgencies
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        self.subjectTypes = try c.decodeIfPresent([String: Int].self, forKey: .subjectTypes) ?? [:]
        self.reasons = try c.decodeIfPresent([String: Int].self, forKey: .reasons) ?? [:]
        self.userTypes = try c.decodeIfPresent([String: Int].self, forKey: .userTypes) ?? [:]
        self.states = try c.decodeIfPresent([String: Int].self, forKey: .states) ?? [:]
        self.issueStatuses = try c.decodeIfPresent([String: Int].self, forKey: .issueStatuses) ?? [:]
        self.reviewRequestTypes = try c.decodeIfPresent([String: Int].self, forKey: .reviewRequestTypes) ?? [:]
        self.accounts = try c.decodeIfPresent([String: Int].self, forKey: .accounts) ?? [:]
        self.categories = try c.decodeIfPresent([String: Int].self, forKey: .categories) ?? [:]
        self.forges = try c.decodeIfPresent([String: Int].self, forKey: .forges) ?? [:]
        self.sourceCategories = try c.decodeIfPresent([String: Int].self, forKey: .sourceCategories) ?? [:]
        self.urgencies = try c.decodeIfPresent([String: Int].self, forKey: .urgencies) ?? [:]
    }

    public static func decode(from json: String) -> FacetCountsModel {
        guard let data = json.data(using: .utf8) else { return FacetCountsModel() }
        return (try? JSONDecoder().decode(FacetCountsModel.self, from: data)) ?? FacetCountsModel()
    }
}
