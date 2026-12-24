import Foundation

/// Lossless Swift `Codable` mirror of Rust Core's `ForgeCueConfig` JSON document.
///
/// Rust Core remains the sole validator, migrator, and owner of `config.json`.
/// All cross-platform fields are preserved verbatim on round-trip even when macOS
/// delegates system-level settings (such as Dark Mode or Increase Contrast) to macOS
/// System Settings per Apple HIG (`dark-mode.md`, `settings.md`).
public struct AppConfigModel: Codable, Equatable, Sendable {
    public var schemaVersion: UInt32
    public var settings: CrossPlatformSettingsModel
    public var ui: UiPreferencesModel
    public var platform: PlatformSettingsModel
    public var filters: PortableFiltersModel

    public init(
        schemaVersion: UInt32 = 1,
        settings: CrossPlatformSettingsModel = .init(),
        ui: UiPreferencesModel = .init(),
        platform: PlatformSettingsModel = .init(),
        filters: PortableFiltersModel = .init()
    ) {
        self.schemaVersion = schemaVersion
        self.settings = settings
        self.ui = ui
        self.platform = platform
        self.filters = filters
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
}

public struct PlatformSettingsModel: Codable, Equatable, Sendable {
    public var showNotifications: Bool = true
    public var playSound: Bool = true
    public var notificationVolume: Int = 20
    public var showNotificationsCountInTray: Bool = true
    public var useUnreadActiveIcon: Bool = true
    public var trayIconAppearance: String = "auto"
    public var openLinks: String = "FOREGROUND"
    public var keyboardShortcut: Bool = true
    public var openShortcut: String = "CommandOrControl+Shift+G"
    public var keepWindowOnBlur: Bool = false
    public var automaticUpdates: String = "default"
    public var showUpdateNotifications: Bool = true

    public init() {}
}

public struct PortableFiltersModel: Codable, Equatable, Sendable {
    public var includeSearchTokens: [String] = []
    public var excludeSearchTokens: [String] = []
    public var userTypes: [String] = []
    public var subjectTypes: [String] = []
    public var states: [String] = []
    public var issueStatuses: [String] = []
    public var reasons: [String] = []
    public var reviewRequestTypes: [String] = []

    public init() {}

    public var activeCount: Int {
        includeSearchTokens.count
            + excludeSearchTokens.count
            + userTypes.count
            + subjectTypes.count
            + states.count
            + issueStatuses.count
            + reasons.count
            + reviewRequestTypes.count
    }

    public var hasActivePortableFilters: Bool {
        activeCount > 0
    }
}

/// Core-computed facet counts decoded from `FfiEngine.facetCountsJson()`.
public struct FacetCountsModel: Codable, Equatable, Sendable {
    public var subjectTypes: [String: Int]
    public var reasons: [String: Int]
    public var userTypes: [String: Int]
    public var states: [String: Int]
    public var issueStatuses: [String: Int]
    public var reviewRequestTypes: [String: Int]
    public var accounts: [String: Int]

    public init(
        subjectTypes: [String: Int] = [:],
        reasons: [String: Int] = [:],
        userTypes: [String: Int] = [:],
        states: [String: Int] = [:],
        issueStatuses: [String: Int] = [:],
        reviewRequestTypes: [String: Int] = [:],
        accounts: [String: Int] = [:]
    ) {
        self.subjectTypes = subjectTypes
        self.reasons = reasons
        self.userTypes = userTypes
        self.states = states
        self.issueStatuses = issueStatuses
        self.reviewRequestTypes = reviewRequestTypes
        self.accounts = accounts
    }

    enum CodingKeys: String, CodingKey {
        case subjectTypes = "subject_types"
        case reasons
        case userTypes = "user_types"
        case states
        case issueStatuses = "issue_statuses"
        case reviewRequestTypes = "review_request_types"
        case accounts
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
    }

    public static func decode(from json: String) -> FacetCountsModel {
        guard let data = json.data(using: .utf8) else { return FacetCountsModel() }
        return (try? JSONDecoder().decode(FacetCountsModel.self, from: data)) ?? FacetCountsModel()
    }
}
