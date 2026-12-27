import ForgeCueFFI
import SwiftUI

/// Sidebar destinations in the full native macOS Inbox window (`NavigationSplitView`).
public enum SidebarDestination: Hashable, Sendable {
    case inbox
    case unread
    case reviewRequests
    case mentions
    case alerts
    case tasks
    case feeds
    case account(String)
    case container(accountId: String, fullName: String)
}

/// Semantic multi-source inbox category aligned 1:1 with Rust Core `InboxCategory`.
public enum InboxCategory: String, CaseIterable, Identifiable, Sendable {
    case all
    case unread
    case reviews
    case mentions
    case alerts
    case tasks
    case feeds

    public var id: String { rawValue }

    public var symbolName: String {
        switch self {
        case .all: return "tray.fill"
        case .unread: return "envelope.badge.fill"
        case .reviews: return "eye"
        case .mentions: return "at"
        case .alerts: return "exclamationmark.shield.fill"
        case .tasks: return "checklist"
        case .feeds: return "dot.radiowaves.up.forward"
        }
    }

    public var tint: Color {
        switch self {
        case .all: return .accentColor
        case .unread: return .blue
        case .reviews: return .orange
        case .mentions: return .indigo
        case .alerts: return .red
        case .tasks: return .teal
        case .feeds: return .green
        }
    }

    public func title(language: AppLanguage) -> String {
        switch self {
        case .all: return L10n.t("category.all", language: language)
        case .unread: return L10n.t("category.unread", language: language)
        case .reviews: return L10n.t("category.reviews", language: language)
        case .mentions: return L10n.t("category.mentions", language: language)
        case .alerts: return L10n.t("category.alerts", language: language)
        case .tasks: return L10n.t("category.tasks", language: language)
        case .feeds: return L10n.t("category.feeds", language: language)
        }
    }
}

/// Quick scope segment inside the Menu Bar Liquid Glass window (`MenuBarExtra`).
public enum PopoverScope: String, CaseIterable, Identifiable, Sendable {
    case all
    case unread
    case reviews

    public var id: String { rawValue }

    public var symbolName: String {
        switch self {
        case .all: return "tray.fill"
        case .unread: return "envelope.badge.fill"
        case .reviews: return "eye.fill"
        }
    }

    public func title(language: AppLanguage) -> String {
        L10n.t("popover.scope.\(rawValue)", language: language)
    }
}

/// Pending destructive remote deletion requiring explicit user confirmation (e.g., Gotify `DELETE /message/{id}`).
public struct PendingRemoteDelete: Identifiable, Equatable, Sendable {
    public let id: String
    public let accountId: String
    public let notificationIds: [String]
    public let displayTitle: String

    public init(accountId: String, notificationIds: [String], displayTitle: String) {
        self.id = "\(accountId):\(notificationIds.joined(separator: ","))"
        self.accountId = accountId
        self.notificationIds = notificationIds
        self.displayTitle = displayTitle
    }
}

/// Target window that owns the active Add Account modal sheet (prevents simultaneous sheets).
public enum AddAccountSheetHost: Equatable, Sendable {
    case mainWindow
    case settings
}

/// Fixed macOS Settings window panes (`settings.md › Desktop (macOS)` — `TabView` in `Settings` scene).
public enum SettingsPane: String, CaseIterable, Identifiable, Sendable {
    case general
    case notifications
    case filters
    case accounts
    case advanced

    public var id: String { rawValue }

    public var symbolName: String {
        switch self {
        case .general: return "gearshape"
        case .notifications: return "bell.badge"
        case .filters: return "line.3.horizontal.decrease"
        case .accounts: return "person.crop.circle"
        case .advanced: return "gearshape.2"
        }
    }

    public func title(language: AppLanguage) -> String {
        L10n.t("settings.pane.\(rawValue)", language: language)
    }
}

/// Thin SwiftUI view model wrapping Core's authoritative `FfiNotificationGroup` (zero Swift re-grouping).
public struct RepoNotificationSection: Identifiable, Sendable {
    public let id: String
    public let accountId: String?
    public let repoFullName: String
    public let subtitle: String?
    public let groupBy: String
    public let sourceCategory: String?
    public let containerKind: String?
    public let unreadCount: Int
    public let notifications: [FfiNotification]

    public init(group: FfiNotificationGroup) {
        self.id = group.key
        self.accountId = group.accountId
        self.repoFullName = group.title
        self.subtitle = group.subtitle
        self.groupBy = group.groupBy
        self.sourceCategory = group.sourceCategory
        self.containerKind = group.containerKind
        self.unreadCount = Int(group.unreadCount)
        self.notifications = group.notifications
    }

    public init(id: String, accountId: String, repoFullName: String, notifications: [FfiNotification]) {
        self.id = id
        self.accountId = accountId
        self.repoFullName = repoFullName
        self.subtitle = nil
        self.groupBy = "REPOSITORY"
        self.sourceCategory = nil
        self.containerKind = nil
        self.unreadCount = notifications.filter(\.unread).count
        self.notifications = notifications
    }
}

/// Per-account pre-grouped popover section backed by Core-computed groups.
public struct AccountPopoverSection: Identifiable, Sendable {
    public let id: String
    public let account: FfiAccount
    public let error: FfiErrorInfo?
    public let notifications: [FfiNotification]
    public let repoSections: [RepoNotificationSection]
}

public extension FfiContainerSummary {
    /// Stable identity excluding volatile `unreadCount` so SwiftUI `List(.sidebar)`
    /// updates badge counts in-place instead of deleting and re-inserting outline rows.
    var stableId: String {
        "\(accountId):\(fullName)"
    }
}

/// Focused scene hook so `⌘F` targets whichever ForgeCue window is currently focused.
public struct FocusSearchActionKey: FocusedValueKey {
    public typealias Value = @MainActor () -> Void
}

public extension FocusedValues {
    var focusSearchAction: (@MainActor () -> Void)? {
        get { self[FocusSearchActionKey.self] }
        set { self[FocusSearchActionKey.self] = newValue }
    }
}
