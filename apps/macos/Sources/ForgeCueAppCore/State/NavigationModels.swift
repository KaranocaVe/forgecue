import CoreTransferable
import ForgeCueFFI
import SwiftUI
import UniformTypeIdentifiers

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

    /// Stable persistence representation for launch state restoration (`launching.md`).
    public var persistenceKey: String {
        switch self {
        case .inbox: return "inbox"
        case .unread: return "unread"
        case .reviewRequests: return "reviews"
        case .mentions: return "mentions"
        case .alerts: return "alerts"
        case .tasks: return "tasks"
        case .feeds: return "feeds"
        case .account(let aid): return "account:\(aid)"
        case .container(let aid, let name): return "container:\(aid)\u{1F}\(name)"
        }
    }

    public init?(persistenceKey: String) {
        switch persistenceKey {
        case "inbox": self = .inbox
        case "unread": self = .unread
        case "reviews": self = .reviewRequests
        case "mentions": self = .mentions
        case "alerts": self = .alerts
        case "tasks": self = .tasks
        case "feeds": self = .feeds
        default:
            if let rest = persistenceKey.stripPrefix("account:"), !rest.isEmpty {
                self = .account(rest)
            } else if let rest = persistenceKey.stripPrefix("container:") {
                let parts = rest.split(separator: "\u{1F}", maxSplits: 1, omittingEmptySubsequences: false)
                guard parts.count == 2, !parts[0].isEmpty, !parts[1].isEmpty else { return nil }
                self = .container(accountId: String(parts[0]), fullName: String(parts[1]))
            } else {
                return nil
            }
        }
    }
}

private extension String {
    func stripPrefix(_ prefix: String) -> String? {
        guard hasPrefix(prefix) else { return nil }
        return String(dropFirst(prefix.count))
    }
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

/// Search scope inside the Main Inbox toolbar search bar (`searching.md › Best practices`).
public enum InboxSearchScope: String, CaseIterable, Identifiable, Hashable, Sendable {
    case currentView
    case allNotifications

    public var id: String { rawValue }

    public func title(language: AppLanguage) -> String {
        switch self {
        case .currentView: return L10n.t("search.scope.current_view", language: language)
        case .allNotifications: return L10n.t("search.scope.all_notifications", language: language)
        }
    }
}

/// Scene host identifier scoping alerts and modal sheets to the invoking surface so two
/// scenes never display duplicate alerts simultaneously (`modality.md › Best practices`).
public enum PresentationHost: Equatable, Sendable {
    case mainWindow
    case menuBarPopover
    case settings
}

/// Single account's destructive remote delete batch inside a potentially multi-account selection.
public struct PendingRemoteDeleteGroup: Equatable, Sendable {
    public let accountId: String
    public let notificationIds: [String]

    public init(accountId: String, notificationIds: [String]) {
        self.accountId = accountId
        self.notificationIds = notificationIds
    }
}

/// Pending destructive remote deletion requiring explicit user confirmation (e.g., Gotify `DELETE /message/{id}`).
/// Preserves per-account groups so multi-account selections never silently drop secondary accounts.
public struct PendingRemoteDelete: Identifiable, Equatable, Sendable {
    public let id: String
    public let groups: [PendingRemoteDeleteGroup]
    public let displayTitle: String
    public let host: PresentationHost

    public var accountId: String { groups.first?.accountId ?? "" }
    public var notificationIds: [String] { groups.flatMap(\.notificationIds) }
    public var totalCount: Int { groups.reduce(0) { $0 + $1.notificationIds.count } }

    public init(
        groups: [PendingRemoteDeleteGroup],
        displayTitle: String,
        host: PresentationHost = .mainWindow
    ) {
        self.groups = groups
        self.id = groups.map { "\($0.accountId):\($0.notificationIds.joined(separator: ","))" }.joined(separator: ";")
        self.displayTitle = displayTitle
        self.host = host
    }

    public init(
        accountId: String,
        notificationIds: [String],
        displayTitle: String,
        host: PresentationHost = .mainWindow
    ) {
        self.init(
            groups: [PendingRemoteDeleteGroup(accountId: accountId, notificationIds: notificationIds)],
            displayTitle: displayTitle,
            host: host
        )
    }
}

/// Pending high-impact irreversible confirmation (Mark All as Read, Reset Settings, Reset Config File, Clear Filters).
public enum PendingConfirmation: Identifiable, Equatable, Sendable {
    case markAllRead(unreadCount: Int, host: PresentationHost)
    case resetSettings
    case resetConfigFile
    case clearPortableFilters(filterCount: Int, host: PresentationHost)

    public var id: String {
        switch self {
        case .markAllRead(let count, let host): return "markAllRead:\(count):\(host)"
        case .resetSettings: return "resetSettings"
        case .resetConfigFile: return "resetConfigFile"
        case .clearPortableFilters(let count, let host): return "clearFilters:\(count):\(host)"
        }
    }

    public var host: PresentationHost {
        switch self {
        case .markAllRead(_, let host): return host
        case .clearPortableFilters(_, let host): return host
        case .resetSettings, .resetConfigFile: return .settings
        }
    }
}

/// Target window that owns the active Add Account modal sheet (prevents simultaneous sheets).
public enum AddAccountSheetHost: Equatable, Sendable {
    case mainWindow
    case settings
}

/// Identifiable request payload driving `.sheet(item:)` so switching forges never leaks stale sheet state.
public struct AddAccountSheetRequest: Identifiable, Equatable, Sendable {
    public let id: UUID
    public let forge: String
    public let hostname: String?
    public let host: AddAccountSheetHost

    public init(
        id: UUID = UUID(),
        forge: String = "github",
        hostname: String? = nil,
        host: AddAccountSheetHost
    ) {
        self.id = id
        self.forge = forge
        self.hostname = hostname
        self.host = host
    }
}

/// Transient status pill state with optional interactive Undo action (`undo-and-redo.md`).
public struct TransientToastState: Identifiable, Equatable, Sendable {
    public let id: UUID
    public let message: String
    public let undoActionId: UUID?

    public init(id: UUID = UUID(), message: String, undoActionId: UUID? = nil) {
        self.id = id
        self.message = message
        self.undoActionId = undoActionId
    }
}

/// Transferable payload for macOS Drag-and-Drop (`.draggable`) and `Edit > Copy` (`.copyable`),
/// ordered highest-to-lowest fidelity (`drag-and-drop.md › Best practices`).
public struct NotificationTransferItem: Transferable, Sendable, Equatable {
    public let title: String
    public let url: URL?

    public init(notification: FfiNotification) {
        self.title = notification.title
        let candidate = notification.htmlUrl.isEmpty ? notification.repoHtmlUrl : notification.htmlUrl
        if let parsed = URL(string: candidate),
           let scheme = parsed.scheme?.lowercased(),
           scheme == "https" || scheme == "http"
        {
            self.url = parsed
        } else {
            self.url = nil
        }
    }

    public init(title: String, url: URL?) {
        self.title = title
        self.url = url
    }

    public var plainTextRepresentation: String {
        if let url {
            return "\(title)\n\(url.absoluteString)"
        }
        return title
    }

    public var copyableString: String {
        url?.absoluteString ?? title
    }

    public static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .url) { item in
            guard let url = item.url else {
                throw CocoaError(.fileNoSuchFile)
            }
            return Data(url.absoluteString.utf8)
        }
        .exportingCondition { $0.url != nil }
        ProxyRepresentation(exporting: { (item: NotificationTransferItem) -> String in
            item.copyableString
        })
    }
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

/// Focused-scene command context published strictly by active Inbox/Popover scenes
/// so macOS menu bar items automatically disable when Settings or modal sheets own focus.
public struct InboxCommandContext {
    public let host: PresentationHost
    public let selectedCount: Int
    public let canOpen: Bool
    public let canCopy: Bool
    public let canMarkRead: Bool
    public let canMarkDone: Bool
    public let doneLabel: String
    public let doneSymbol: String
    public let canUnsubscribe: Bool
    public let canResolve: Bool
    public let canMarkRepoRead: Bool
    public let canMarkRepoDone: Bool
    public let repoDoneUsesDismiss: Bool
    public let selectedRepoLabel: String?
    public let canSelectAll: Bool
    public let openSelected: @MainActor () -> Void
    public let copySelected: @MainActor () -> Void
    public let markSelectedRead: @MainActor () -> Void
    public let markSelectedDone: @MainActor () -> Void
    public let unsubscribeSelected: @MainActor () -> Void
    public let resolveSelected: @MainActor () -> Void
    public let markRepoRead: @MainActor () -> Void
    public let markRepoDone: @MainActor () -> Void
    public let selectAll: @MainActor () -> Void
    public let requestMarkAllRead: @MainActor () -> Void
    public let focusSearch: @MainActor () -> Void

    public init(
        host: PresentationHost,
        selectedCount: Int,
        canOpen: Bool,
        canCopy: Bool,
        canMarkRead: Bool,
        canMarkDone: Bool,
        doneLabel: String,
        doneSymbol: String,
        canUnsubscribe: Bool,
        canResolve: Bool,
        canMarkRepoRead: Bool,
        canMarkRepoDone: Bool,
        repoDoneUsesDismiss: Bool = false,
        selectedRepoLabel: String?,
        canSelectAll: Bool,
        openSelected: @escaping @MainActor () -> Void,
        copySelected: @escaping @MainActor () -> Void,
        markSelectedRead: @escaping @MainActor () -> Void,
        markSelectedDone: @escaping @MainActor () -> Void,
        unsubscribeSelected: @escaping @MainActor () -> Void,
        resolveSelected: @escaping @MainActor () -> Void,
        markRepoRead: @escaping @MainActor () -> Void,
        markRepoDone: @escaping @MainActor () -> Void,
        selectAll: @escaping @MainActor () -> Void,
        requestMarkAllRead: @escaping @MainActor () -> Void,
        focusSearch: @escaping @MainActor () -> Void
    ) {
        self.host = host
        self.selectedCount = selectedCount
        self.canOpen = canOpen
        self.canCopy = canCopy
        self.canMarkRead = canMarkRead
        self.canMarkDone = canMarkDone
        self.doneLabel = doneLabel
        self.doneSymbol = doneSymbol
        self.canUnsubscribe = canUnsubscribe
        self.canResolve = canResolve
        self.canMarkRepoRead = canMarkRepoRead
        self.canMarkRepoDone = canMarkRepoDone
        self.repoDoneUsesDismiss = repoDoneUsesDismiss
        self.selectedRepoLabel = selectedRepoLabel
        self.canSelectAll = canSelectAll
        self.openSelected = openSelected
        self.copySelected = copySelected
        self.markSelectedRead = markSelectedRead
        self.markSelectedDone = markSelectedDone
        self.unsubscribeSelected = unsubscribeSelected
        self.resolveSelected = resolveSelected
        self.markRepoRead = markRepoRead
        self.markRepoDone = markRepoDone
        self.selectAll = selectAll
        self.requestMarkAllRead = requestMarkAllRead
        self.focusSearch = focusSearch
    }
}

public struct InboxCommandContextKey: FocusedValueKey {
    public typealias Value = InboxCommandContext
}

/// Focused scene hook so `⌘F` / `⌥⌘F` targets whichever ForgeCue inbox window is currently focused.
public struct FocusSearchActionKey: FocusedValueKey {
    public typealias Value = @MainActor () -> Void
}

public extension FocusedValues {
    var focusSearchAction: (@MainActor () -> Void)? {
        get { self[FocusSearchActionKey.self] }
        set { self[FocusSearchActionKey.self] = newValue }
    }

    var inboxCommandContext: InboxCommandContext? {
        get { self[InboxCommandContextKey.self] }
        set { self[InboxCommandContextKey.self] = newValue }
    }
}
