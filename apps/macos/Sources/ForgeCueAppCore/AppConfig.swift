import Foundation

/// Swift Codable mirror of Rust Core's `ForgeCueConfig` JSON document.
/// Core remains the sole validator and owner of `config.json`.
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
    public var showStatusIconColors: Bool = false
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

    public var hasActivePortableFilters: Bool {
        !includeSearchTokens.isEmpty
            || !excludeSearchTokens.isEmpty
            || !userTypes.isEmpty
            || !subjectTypes.isEmpty
            || !states.isEmpty
            || !issueStatuses.isEmpty
            || !reasons.isEmpty
            || !reviewRequestTypes.isEmpty
    }
}
