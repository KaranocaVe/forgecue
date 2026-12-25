import AppKit
import ForgeCueFFI
import Foundation
import Observation
import SwiftUI

enum CoreObserverMessage: Sendable {
    case event(FfiStateEvent)
    case progress(FfiSyncProgress)
    case resync(UInt64)
}

/// Central `@Observable @MainActor` state bridge connecting pure SwiftUI scenes
/// (`MenuBarExtra`, `Window("inbox")`, `Settings`, `Commands`) to Rust Core (`FfiEngine`).
///
/// Strictly contains ZERO notification business logic: sync scheduling, filtering,
/// sorting, grouping, retry, token storage, and persistence live exclusively inside Rust Core.
@Observable
@MainActor
public final class AppStore {
    public internal(set) var snapshot: FfiStateSnapshot
    public internal(set) var providers: [FfiProviderDescriptor]
    public internal(set) var config: AppConfigModel
    public internal(set) var facetCounts: FacetCountsModel
    public internal(set) var localAccountFilters: [String] = []
    public internal(set) var visibleNotifications: [FfiNotification] = []
    public internal(set) var groupedVisibleSections: [RepoNotificationSection] = []
    public internal(set) var popoverItems: [FfiNotification] = []
    public internal(set) var popoverAccountSections: [AccountPopoverSection] = []
    public internal(set) var availableRepositories: [(name: String, count: Int)] = []
    public internal(set) var syncProgress: FfiSyncProgress = .init(
        inProgress: false,
        completedAccounts: 0,
        totalAccounts: 0
    )

    // Pre-indexed O(1) lookup caches (rebuilt only on snapshot refresh)
    public internal(set) var accountsById: [String: FfiAccount] = [:]
    public internal(set) var bucketsByAccountId: [String: FfiAccountNotifications] = [:]
    public internal(set) var actionFailuresByKey: [String: FfiActionFailure] = [:]

    // View & navigation state
    public var searchText: String = "" {
        didSet {
            if !suppressRequery {
                requeryAllSurfaces()
            }
        }
    }
    public var sidebarSelection: SidebarDestination = .inbox {
        didSet {
            if !suppressRequery {
                if sidebarSelection != .inbox && activeCategory != .all {
                    suppressRequery = true
                    activeCategory = .all
                    suppressRequery = false
                }
                requeryVisibleNotifications(preserveAdjacentSelection: false)
            }
        }
    }
    public var activeCategory: InboxCategory = .all {
        didSet {
            if !suppressRequery {
                requeryVisibleNotifications(preserveAdjacentSelection: false)
            }
        }
    }
    public var popoverScope: PopoverScope = .all {
        didSet {
            if !suppressRequery {
                requeryPopoverNotifications(preserveAdjacentSelection: false)
            }
        }
    }
    public var selectedSettingsPane: SettingsPane = {
        if let raw = UserDefaults.standard.string(forKey: "forgecue.settings.selectedPane"),
           let pane = SettingsPane(rawValue: raw)
        {
            return pane
        }
        return .general
    }() {
        didSet {
            UserDefaults.standard.set(selectedSettingsPane.rawValue, forKey: "forgecue.settings.selectedPane")
        }
    }
    public var selectedNotificationKey: String?
    public var expandedPopoverNotificationKey: String?
    public var popoverSelectedKey: String?
    public var collapsedAccountIds: Set<String> = []
    public var collapsedRepoKeys: Set<String> = []

    // Feedback & ephemeral UI state
    public var transientStatusMessage: String?
    public var lastErrorMessage: String?
    public var dismissedSsoBanner: Bool = false
    public var globalShortcutConflict: Bool = false
    public var loginItemStatus: LoginItemController.Status = .unavailable
    public var searchFocusRequestToken: Int = 0

    // Add Account modal sheet & OAuth Device Flow state
    public var presentingAddAccountForge: String?
    public var addAccountSheetHost: AddAccountSheetHost?
    public var activeDeviceFlow: FfiDeviceFlowSession?
    public var deviceFlowPolling: Bool = false
    public var deviceFlowErrorMessage: String?

    // SwiftUI Scene action hooks (registered by ForgeCueApp scenes)
    public var onToggleMenuBarPopover: (() -> Void)?
    public var onOpenMainWindow: (() -> Void)?
    public var onOpenSettings: ((SettingsPane?) -> Void)?

    // Internal collaborators accessed by AppStore extensions
    let engine: FfiEngine
    let notificationsDelivery = NativeNotificationDelivery()
    let lifecycleBridge = SystemLifecycleBridge()
    let hotKeyManager = GlobalHotKeyManager()
    var subscription: FfiSubscription?
    var observerStreamTask: Task<Void, Never>?
    var observerContinuation: AsyncStream<CoreObserverMessage>.Continuation?
    var activeDeviceFlowCancel: FfiCancelToken?
    var deviceFlowTask: Task<Void, Never>?
    var transientStatusTask: Task<Void, Never>?
    var lastShortcutConfig: (enabled: Bool, accelerator: String)?
    var suppressRequery: Bool = false
    private var isStarted: Bool = false

    public init(engine: FfiEngine) {
        self.engine = engine
        self.snapshot = engine.snapshot()
        self.providers = engine.listProviders()
        self.config = AppConfigModel.decode(from: (try? engine.getConfigJson()) ?? "{}")
        self.facetCounts = FacetCountsModel(ffi: engine.facetCounts())
        self.localAccountFilters = engine.localAccountFilters()
        self.loginItemStatus = LoginItemController.currentStatus()
        self.rebuildSnapshotIndexes()
        self.requeryAllSurfaces()
    }

    // MARK: - Derived Read-Only Properties

    public var effectiveLanguage: AppLanguage {
        AppLanguage.resolveEffective(preference: config.ui.language)
    }

    public var hasActiveFilters: Bool {
        config.filters.hasActivePortableFilters
            || !localAccountFilters.isEmpty
            || activeCategory != .all
            || !searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    public var activeFilterCount: Int {
        config.filters.activeCount + localAccountFilters.count
    }

    public var reviewRequestsCount: Int {
        (facetCounts.reasons["review_requested"] ?? 0)
            + (facetCounts.reasons["approval_requested"] ?? 0)
            + (facetCounts.reasons["attention_requested"] ?? 0)
    }

    public var mentionsCount: Int {
        (facetCounts.reasons["mention"] ?? 0)
            + (facetCounts.reasons["team_mention"] ?? 0)
            + (facetCounts.reasons["reply"] ?? 0)
    }

    public func provider(for id: String) -> FfiProviderDescriptor? {
        providers.first(where: { $0.id == id })
    }

    public func accountWebUrls(for accountId: String) -> FfiAccountWebUrls? {
        try? engine.accountWebUrls(accountId: accountId)
    }

    public var assignedCount: Int {
        facetCounts.reasons["assign"] ?? 0
    }

    public var primaryAccount: FfiAccount? {
        snapshot.accounts.first(where: \.isPrimary) ?? snapshot.accounts.first
    }

    public var needsSsoBanner: Bool {
        !dismissedSsoBanner && snapshot.accountNotifications.contains(where: \.ssoRequired)
    }

    public var menuBarPresentation: PresentationMapping.MenuBarPresentation {
        PresentationMapping.menuBarPresentation(
            status: snapshot.status,
            isOnline: snapshot.isOnline,
            unreadCount: snapshot.unreadCount,
            showCount: config.platform.showNotificationsCountInTray,
            useUnreadActiveIcon: config.platform.useUnreadActiveIcon,
            language: effectiveLanguage
        )
    }

    public var selectedNotification: FfiNotification? {
        guard let key = selectedNotificationKey else { return nil }
        return visibleNotifications.first(where: { $0.compositeKey == key })
    }

    public func account(for id: String) -> FfiAccount? {
        accountsById[id]
    }

    public func bucket(for accountId: String) -> FfiAccountNotifications? {
        bucketsByAccountId[accountId]
    }

    public func actionFailure(for compositeKey: String) -> FfiActionFailure? {
        actionFailuresByKey[compositeKey]
    }

    /// Cached popover notification list (zero FFI call inside SwiftUI `body`).
    public func popoverNotifications() -> [FfiNotification] {
        popoverItems
    }

    /// Apple Mail-style window toolbar subtitle (e.g., "12 notifications, 5 unread").
    public func currentWindowSubtitle(language: AppLanguage) -> String {
        let total = visibleNotifications.count
        if hasActiveFilters {
            return L10n.f("inbox.subtitle_filtered", language: language, total)
        }
        guard total > 0 else {
            return L10n.t("inbox.subtitle_zero", language: language)
        }
        let unread = visibleNotifications.filter(\.unread).count
        if unread > 0 {
            return L10n.f("inbox.subtitle_counts", language: language, total, unread)
        }
        return L10n.f("inbox.subtitle_all_read", language: language, total)
    }

    public func openSettings(pane: SettingsPane? = nil) {
        if let pane {
            selectedSettingsPane = pane
        }
        onOpenSettings?(pane)
    }

    public func presentAddAccountSheet(forge: String = "github", host: AddAccountSheetHost) {
        if host == .settings {
            openSettings(pane: .accounts)
        }
        addAccountSheetHost = host
        presentingAddAccountForge = forge
    }

    public func dismissAddAccountSheet() {
        cancelDeviceFlow()
        presentingAddAccountForge = nil
        addAccountSheetHost = nil
    }

    // MARK: - Engine Lifecycle (Strict FIFO AsyncStream Event Processing)

    public func start() async {
        guard !isStarted else { return }
        isStarted = true

        let (stream, continuation) = AsyncStream<CoreObserverMessage>.makeStream()
        self.observerContinuation = continuation
        self.observerStreamTask = Task { @MainActor [weak self] in
            for await msg in stream {
                guard let self else { break }
                switch msg {
                case .event(let event):
                    self.handleCoreEvent(event)
                case .progress(let progress):
                    self.syncProgress = progress
                case .resync:
                    self.refreshSnapshotFromCore()
                }
            }
        }

        let observer = CoreEventObserverBridge(continuation: continuation)
        do {
            let sub = try await engine.subscribe(observer: observer)
            self.subscription = sub
            self.snapshot = sub.initialSnapshot()
            try await engine.start()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }

        notificationsDelivery.configure(
            language: effectiveLanguage,
            onMarkAsRead: { [weak self] aid, nid in
                await self?.markAsRead(accountId: aid, ids: [nid])
            },
            onMarkAsDone: { [weak self] aid, nid in
                await self?.markAsDone(accountId: aid, ids: [nid])
            },
            onOpenNotification: { [weak self] aid, nid in
                await self?.openNotification(accountId: aid, notificationId: nid)
            },
            onShowInbox: { [weak self] in
                self?.onOpenMainWindow?()
            }
        )

        let eng = self.engine
        lifecycleBridge.start(
            onSleep: { eng.notifySystemSleep() },
            onWake: { eng.notifySystemWake() },
            onNetworkChange: { online in eng.notifyNetworkChange(online: online) }
        )

        syncGlobalShortcutIfChanged()
        refreshSnapshotFromCore()
    }

    public func shutdown() async {
        cancelDeviceFlow()
        transientStatusTask?.cancel()
        transientStatusTask = nil
        hotKeyManager.unregister()
        lifecycleBridge.stop()
        subscription?.unsubscribe()
        subscription = nil
        observerContinuation?.finish()
        observerContinuation = nil
        observerStreamTask?.cancel()
        observerStreamTask = nil
        isStarted = false
        try? await engine.shutdown()
    }

    public func handleSurfaceFocused() {
        loginItemStatus = LoginItemController.currentStatus()
        Task {
            _ = try? await engine.notifyWindowFocused()
        }
    }

    // MARK: - Core Snapshot & Zero-Duplication Querying

    private func handleCoreEvent(_ event: FfiStateEvent) {
        switch event {
        case .newNotificationsArrived(_, let arriving):
            notificationsDelivery.deliverNewNotifications(
                arriving,
                language: effectiveLanguage,
                showSystemAlert: config.platform.showNotifications,
                playSound: config.platform.playSound,
                volume: config.platform.notificationVolume
            )
            refreshSnapshotFromCore()
        case .notificationsCleared(_, let keys):
            refreshSnapshotFromCore()
            notificationsDelivery.removeCleared(
                compositeKeys: keys,
                hasRemainingUnread: snapshot.unreadCount > 0
            )
        case .configChanged:
            if let raw = try? engine.getConfigJson() {
                self.config = AppConfigModel.decode(from: raw)
            }
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
        default:
            refreshSnapshotFromCore()
        }
    }

    public func refreshSnapshotFromCore() {
        self.snapshot = engine.snapshot()
        self.facetCounts = FacetCountsModel(ffi: engine.facetCounts())
        self.localAccountFilters = engine.localAccountFilters()
        self.rebuildSnapshotIndexes()
        self.requeryAllSurfaces()
    }

    func rebuildSnapshotIndexes() {
        var acctMap: [String: FfiAccount] = [:]
        acctMap.reserveCapacity(snapshot.accounts.count)
        for acct in snapshot.accounts {
            acctMap[acct.id] = acct
        }
        accountsById = acctMap

        var bucketMap: [String: FfiAccountNotifications] = [:]
        bucketMap.reserveCapacity(snapshot.accountNotifications.count)
        var repoCounts: [String: Int] = [:]
        var repoOrder: [String] = []
        for bucket in snapshot.accountNotifications {
            bucketMap[bucket.accountId] = bucket
            for n in bucket.notifications {
                if repoCounts[n.repoFullName] == nil {
                    repoOrder.append(n.repoFullName)
                }
                repoCounts[n.repoFullName, default: 0] += 1
            }
        }
        bucketsByAccountId = bucketMap
        availableRepositories = repoOrder.map { ($0, repoCounts[$0] ?? 0) }

        var failMap: [String: FfiActionFailure] = [:]
        failMap.reserveCapacity(snapshot.actionFailures.count)
        for fail in snapshot.actionFailures {
            failMap["\(fail.accountId):\(fail.notificationId)"] = fail
        }
        actionFailuresByKey = failMap
    }

    func requeryAllSurfaces() {
        requeryVisibleNotifications()
        requeryPopoverNotifications()
    }

    /// Query visible notifications via Rust Core (`FfiEngine.queryNotifications` / `queryGroupedNotifications`),
    /// delegating ALL sidebar destination and Apple Mail category predicates to Rust Core.
    public func requeryVisibleNotifications(preserveAdjacentSelection: Bool = true) {
        let previousItems = self.visibleNotifications
        let previousSelectedIndex = selectedNotificationKey.flatMap { key in
            previousItems.firstIndex(where: { $0.compositeKey == key })
        }

        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        var queryAccountIds = localAccountFilters
        var unreadOnly: Bool? = (activeCategory == .unread) ? true : nil
        var reasons: [String] = []
        var repository: String? = nil

        switch sidebarSelection {
        case .inbox:
            break
        case .unread:
            unreadOnly = true
        case .reviewRequests:
            reasons = ["review_requested", "approval_requested", "attention_requested"]
        case .mentions:
            reasons = ["mention", "team_mention", "reply"]
        case .assigned:
            reasons = ["assign"]
        case .account(let aid):
            queryAccountIds = [aid]
        case .repository(let repoFullName):
            repository = repoFullName
        }

        let categorySlug: String? = (activeCategory == .all || activeCategory == .unread)
            ? nil
            : activeCategory.rawValue

        let params = FfiQueryParams(
            searchQuery: trimmed.isEmpty ? nil : trimmed,
            accountIds: queryAccountIds,
            unreadOnly: unreadOnly,
            reasons: reasons,
            repository: repository,
            category: categorySlug,
            sortOrder: config.ui.groupBy == "DATE" ? "updated_desc" : "stabilized",
            applyAccountFilter: true,
            limit: nil
        )

        let results = engine.queryNotifications(params: params)
        self.visibleNotifications = results

        if config.ui.groupBy == "REPOSITORY" {
            self.groupedVisibleSections = buildRepoSections(from: results)
        } else {
            self.groupedVisibleSections = []
        }

        if let sel = selectedNotificationKey,
           !results.contains(where: { $0.compositeKey == sel })
        {
            if preserveAdjacentSelection, let oldIdx = previousSelectedIndex, !results.isEmpty {
                selectedNotificationKey = results[min(oldIdx, results.count - 1)].compositeKey
            } else {
                selectedNotificationKey = nil
            }
        }
    }

    /// Re-query and cache notifications for the Menu Bar Window so SwiftUI `body` never invokes FFI.
    public func requeryPopoverNotifications(preserveAdjacentSelection: Bool = true) {
        let previousItems = self.popoverItems
        let previousSelectedIndex = popoverSelectedKey.flatMap { key in
            previousItems.firstIndex(where: { $0.compositeKey == key })
        }

        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        let params = FfiQueryParams(
            searchQuery: trimmed.isEmpty ? nil : trimmed,
            accountIds: localAccountFilters,
            unreadOnly: popoverScope == .unread ? true : nil,
            reasons: popoverScope == .reviews ? ["review_requested", "approval_requested", "attention_requested"] : [],
            repository: nil,
            category: nil,
            sortOrder: config.ui.groupBy == "DATE" ? "updated_desc" : "stabilized",
            applyAccountFilter: true,
            limit: nil
        )
        let results = engine.queryNotifications(params: params)
        self.popoverItems = results

        let groupedByAccount = Dictionary(grouping: results, by: \.accountId)
        var sections: [AccountPopoverSection] = []
        sections.reserveCapacity(snapshot.accounts.count)
        for account in snapshot.accounts {
            let acctItems = groupedByAccount[account.id] ?? []
            let bucketErr = bucketsByAccountId[account.id]?.error
            guard !acctItems.isEmpty || bucketErr != nil else { continue }
            let repos = config.ui.groupBy == "REPOSITORY" ? buildRepoSections(from: acctItems) : []
            sections.append(AccountPopoverSection(
                id: account.id,
                account: account,
                error: bucketErr,
                notifications: acctItems,
                repoSections: repos
            ))
        }
        self.popoverAccountSections = sections

        if let exp = expandedPopoverNotificationKey,
           !results.contains(where: { $0.compositeKey == exp })
        {
            expandedPopoverNotificationKey = nil
        }
        if let sel = popoverSelectedKey,
           !results.contains(where: { $0.compositeKey == sel })
        {
            if preserveAdjacentSelection, let oldIdx = previousSelectedIndex, !results.isEmpty {
                popoverSelectedKey = results[min(oldIdx, results.count - 1)].compositeKey
            } else {
                popoverSelectedKey = nil
            }
        }
    }

    private func buildRepoSections(from items: [FfiNotification]) -> [RepoNotificationSection] {
        var order: [String] = []
        var grouped: [String: [FfiNotification]] = [:]
        for item in items {
            let key = "\(item.accountId):\(item.repoFullName)"
            if grouped[key] == nil {
                order.append(key)
            }
            grouped[key, default: []].append(item)
        }
        return order.compactMap { key in
            guard let list = grouped[key], let first = list.first else { return nil }
            return RepoNotificationSection(
                id: key,
                accountId: first.accountId,
                repoFullName: first.repoFullName,
                notifications: list
            )
        }
    }

    public func focusSearchField() {
        searchFocusRequestToken &+= 1
    }

    public func showTransientStatus(_ message: String) {
        transientStatusTask?.cancel()
        transientStatusMessage = message
        transientStatusTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(2.5))
            guard !Task.isCancelled, let self, self.transientStatusMessage == message else { return }
            self.transientStatusMessage = nil
        }
    }
}

private final class CoreEventObserverBridge: FfiEventObserver, @unchecked Sendable {
    private let continuation: AsyncStream<CoreObserverMessage>.Continuation

    init(continuation: AsyncStream<CoreObserverMessage>.Continuation) {
        self.continuation = continuation
    }

    func onEvent(event: FfiStateEvent) {
        continuation.yield(.event(event))
    }

    func onProgress(progress: FfiSyncProgress) {
        continuation.yield(.progress(progress))
    }

    func onResyncRequired(latestRevision: UInt64) {
        continuation.yield(.resync(latestRevision))
    }
}
