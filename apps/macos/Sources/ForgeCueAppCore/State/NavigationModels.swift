import ForgeCueFFI
import SwiftUI

/// Sidebar destinations in the full native macOS Inbox window (`NavigationSplitView`).
public enum SidebarDestination: Hashable, Sendable {
    case inbox
    case unread
    case reviewRequests
    case mentions
    case assigned
    case alerts
    case account(String)
    case repository(String)
}

/// Apple Mail-style Category Capsule filter bar at the top of the Inbox list column.
public enum InboxCategory: String, CaseIterable, Identifiable, Sendable {
    case all
    case reviews
    case mentions
    case checks
    case unread

    public var id: String { rawValue }

    public var symbolName: String {
        switch self {
        case .all: return "tray.fill"
        case .reviews: return "eye"
        case .mentions: return "at"
        case .checks: return "checkmark.shield.fill"
        case .unread: return "envelope.badge.fill"
        }
    }

    public var tint: Color {
        switch self {
        case .all: return .accentColor
        case .reviews: return .orange
        case .mentions: return .indigo
        case .checks: return .green
        case .unread: return .blue
        }
    }

    public func title(language: AppLanguage) -> String {
        switch self {
        case .all: return L10n.t("category.all", language: language)
        case .reviews: return L10n.t("category.reviews", language: language)
        case .mentions: return L10n.t("category.mentions", language: language)
        case .checks: return L10n.t("category.ci", language: language)
        case .unread: return L10n.t("category.unread", language: language)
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

/// Pre-grouped repository section cached by `AppStore` to avoid O(N) re-grouping during SwiftUI renders.
public struct RepoNotificationSection: Identifiable, Sendable {
    public let id: String
    public let accountId: String
    public let repoFullName: String
    public let notifications: [FfiNotification]
}

/// Per-account pre-grouped popover section cached by `AppStore`.
public struct AccountPopoverSection: Identifiable, Sendable {
    public let id: String
    public let account: FfiAccount
    public let error: FfiErrorInfo?
    public let notifications: [FfiNotification]
    public let repoSections: [RepoNotificationSection]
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
