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
    public internal(set) var popoverGroups: [RepoNotificationSection] = []
    public internal(set) var availableContainers: [FfiContainerSummary] = []
    public internal(set) var syncProgress: FfiSyncProgress = .init(
        inProgress: false,
        completedAccounts: 0,
        totalAccounts: 0
    )

    // Pre-indexed O(1) lookup caches (rebuilt only on snapshot refresh)
    public internal(set) var accountsById: [String: FfiAccount] = [:]
    public internal(set) var bucketsByAccountId: [String: FfiAccountNotifications] = [:]
    public internal(set) var actionFailuresByKey: [String: FfiActionFailure] = [:]
    public internal(set) var perAccountUnreadById: [String: Int] = [:]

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
    public var isMenuBarPopoverActive: Bool = false
    public var collapsedAccountIds: Set<String> = []
    public var collapsedRepoKeys: Set<String> = []

    // Feedback & ephemeral UI state
    public var transientStatusMessage: String?
    public var lastErrorMessage: String?
    public var dismissedSsoBanner: Bool = false
    public var globalShortcutConflict: Bool = false
    public var loginItemStatus: LoginItemController.Status = .unavailable
    public var osNotificationStatus: OSNotificationAuthorizationStatus = .unbundled
    public var searchFocusRequestToken: Int = 0
    public var pendingOpenMainWindow: Bool = false

    // Add Account modal sheet, destructive confirmation & OAuth Device Flow state
    public var presentingAddAccountForge: String?
    public var presentingAddAccountHostname: String?
    public var addAccountSheetHost: AddAccountSheetHost?
    public var pendingRemoteDelete: PendingRemoteDelete?
    public var activeDeviceFlow: FfiDeviceFlowSession?
    public var deviceFlowPolling: Bool = false
    public var deviceFlowErrorMessage: String?

    // SwiftUI Scene action hooks (registered by ForgeCueApp scenes)
    public var onToggleMenuBarPopover: (() -> Void)?
    public var onOpenMainWindow: (() -> Void)?
    public var onOpenSettings: ((SettingsPane?) -> Void)?

    // Software updater (Sparkle 2; safely inert outside Sparkle-configured .app bundles)
    public let updater = SparkleUpdaterController()

    /// Strictly opt-in display-only transform used exclusively by offline screenshot capture harnesses
    /// (always `nil` in production).
    public var screenshotDemoNotificationDecorator: ((FfiNotification) -> FfiNotification)?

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
    var systemStatusRefreshTask: Task<Void, Never>?
    var deferredSheetTask: Task<Void, Never>?
    var localAccountFilterGeneration: UInt64 = 0
    var pendingLocalAccountFilters: [String]?
    var lastShortcutConfig: (enabled: Bool, accelerator: String)?
    var suppressRequery: Bool = false
    private var startTask: Task<Void, Never>?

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
        facetCounts.categories["reviews"] ?? 0
    }

    public var mentionsCount: Int {
        facetCounts.categories["mentions"] ?? 0
    }

    public var alertsCount: Int {
        facetCounts.categories["alerts"] ?? 0
    }

    public var tasksCount: Int {
        facetCounts.categories["tasks"] ?? 0
    }

    public var feedsCount: Int {
        facetCounts.categories["feeds"] ?? 0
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
            unreadCount: snapshot.badgeCount,
            showCount: config.platform.showNotificationsCountInTray,
            useUnreadActiveIcon: config.platform.useUnreadActiveIcon,
            language: effectiveLanguage
        )
    }

    public var selectedNotification: FfiNotification? {
        guard let key = selectedNotificationKey else { return nil }
        return visibleNotifications.first(where: { $0.compositeKey == key })
    }

    public var selectedPopoverNotification: FfiNotification? {
        guard let key = popoverSelectedKey else { return nil }
        return popoverItems.first(where: { $0.compositeKey == key })
    }

    /// Notification currently targeted by menu-bar keyboard shortcuts (`⌘D`, `⇧⌘R`, `⇧⌘U`, `⇧⌘C`, `⌘↩`, `⇧⌥⌘R`):
    /// uses the Menu Bar popover selection when the popover is open, otherwise the Main Inbox window selection.
    public var activeActionNotification: FfiNotification? {
        isMenuBarPopoverActive ? selectedPopoverNotification : selectedNotification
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
            return L10n.plural("inbox.subtitle_filtered", count: total, language: language)
        }
        guard total > 0 else {
            return L10n.t("inbox.subtitle_zero", language: language)
        }
        let unread = visibleNotifications.filter(\.unread).count
        if unread > 0 {
            return L10n.f("inbox.subtitle_counts", language: language, total, unread)
        }
        return L10n.plural("inbox.subtitle_all_read", count: total, language: language)
    }

    public func openSettings(pane: SettingsPane? = nil) {
        if let pane {
            selectedSettingsPane = pane
        }
        onOpenSettings?(pane)
    }

    public func presentAddAccountSheet(
        forge: String = "github",
        hostname: String? = nil,
        host: AddAccountSheetHost
    ) {
        deferredSheetTask?.cancel()
        deferredSheetTask = nil

        if host == .settings {
            openSettings(pane: .accounts)
            if onOpenSettings != nil {
                // Wait for a newly materialized Settings NSWindow before attaching `.sheet(isPresented:)`
                // so macOS never silently drops the sheet on cold launch.
                deferredSheetTask = Task { @MainActor [weak self] in
                    if let app = NSApp {
                        for _ in 0..<20 {
                            let ready = app.windows.contains { win in
                                guard win.isVisible else { return false }
                                let id = (win.identifier?.rawValue ?? "").lowercased()
                                let cls = NSStringFromClass(type(of: win))
                                return id.contains("settings") || id.contains("preferences")
                                    || cls.contains("Settings") || cls.contains("Preferences")
                            }
                            if ready { break }
                            try? await Task.sleep(for: .milliseconds(25))
                            if Task.isCancelled { return }
                        }
                        try? await Task.sleep(for: .milliseconds(30))
                    } else {
                        try? await Task.sleep(for: .milliseconds(60))
                    }
                    guard !Task.isCancelled, let self else { return }
                    self.deferredSheetTask = nil
                    self.addAccountSheetHost = host
                    self.presentingAddAccountHostname = hostname
                    self.presentingAddAccountForge = forge
                }
                return
            }
        }
        addAccountSheetHost = host
        presentingAddAccountHostname = hostname
        presentingAddAccountForge = forge
    }

    public func dismissAddAccountSheet() {
        deferredSheetTask?.cancel()
        deferredSheetTask = nil
        cancelDeviceFlow()
        presentingAddAccountForge = nil
        presentingAddAccountHostname = nil
        addAccountSheetHost = nil
    }

    /// Must be called synchronously inside `applicationDidFinishLaunching` BEFORE any `await`
    /// so macOS never drops cold-launch notification clicks or quick-action responses.
    public func installNotificationDelegateEarly() {
        notificationsDelivery.installCallbacks(
            onMarkAsRead: { [weak self] aid, nid in
                await self?.start()
                await self?.markAsRead(accountId: aid, ids: [nid])
            },
            onMarkAsDone: { [weak self] aid, nid in
                await self?.start()
                await self?.markAsDone(accountId: aid, ids: [nid])
            },
            onOpenNotification: { [weak self] aid, nid in
                await self?.start()
                await self?.openNotification(accountId: aid, notificationId: nid)
            },
            onShowInbox: { [weak self] in
                guard let self else { return }
                if let openMain = self.onOpenMainWindow {
                    openMain()
                } else {
                    self.pendingOpenMainWindow = true
                }
            }
        )
        notificationsDelivery.installDelegateIfBundled(language: effectiveLanguage)
    }

    /// Refreshes both Launch at Login (`SMAppService`) and live macOS notification authorization status.
    public func refreshSystemIntegrationStatuses() {
        loginItemStatus = LoginItemController.currentStatus()
        systemStatusRefreshTask?.cancel()
        systemStatusRefreshTask = Task { @MainActor [weak self] in
            guard let self else { return }
            let status = await self.notificationsDelivery.currentAuthorizationStatus()
            guard !Task.isCancelled else { return }
            self.osNotificationStatus = status
        }
    }

    /// Prompts macOS for notification authorization and updates `osNotificationStatus`.
    public func requestNotificationPermission() async {
        let status = await notificationsDelivery.requestAuthorization()
        osNotificationStatus = status
        if status == .authorized {
            lastErrorMessage = nil
        }
    }

    // MARK: - Engine Lifecycle (Strict FIFO AsyncStream Event Processing)

    public func start() async {
        if let existing = startTask {
            await existing.value
            return
        }
        let task = Task { @MainActor in
            await self.performStart()
        }
        startTask = task
        await task.value
    }

    private func performStart() async {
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

        self.loginItemStatus = LoginItemController.currentStatus()
        self.osNotificationStatus = await notificationsDelivery.configure(
            language: effectiveLanguage,
            showNotifications: config.platform.showNotifications,
            onMarkAsRead: { [weak self] aid, nid in
                await self?.start()
                await self?.markAsRead(accountId: aid, ids: [nid])
            },
            onMarkAsDone: { [weak self] aid, nid in
                await self?.start()
                await self?.markAsDone(accountId: aid, ids: [nid])
            },
            onOpenNotification: { [weak self] aid, nid in
                await self?.start()
                await self?.openNotification(accountId: aid, notificationId: nid)
            },
            onShowInbox: { [weak self] in
                guard let self else { return }
                if let openMain = self.onOpenMainWindow {
                    openMain()
                } else {
                    self.pendingOpenMainWindow = true
                }
            }
        )

        let eng = self.engine
        lifecycleBridge.start(
            onSleep: { eng.notifySystemSleep() },
            onWake: { eng.notifySystemWake() },
            onNetworkChange: { online in eng.notifyNetworkChange(online: online) }
        )

        syncGlobalShortcutIfChanged()
        updater.start { [weak self] in
            self?.config.platform.showUpdateNotifications ?? true
        }
        refreshSnapshotFromCore()
    }

    public func shutdown() async {
        cancelDeviceFlow()
        transientStatusTask?.cancel()
        transientStatusTask = nil
        systemStatusRefreshTask?.cancel()
        systemStatusRefreshTask = nil
        deferredSheetTask?.cancel()
        deferredSheetTask = nil
        pendingLocalAccountFilters = nil
        hotKeyManager.unregister()
        lifecycleBridge.stop()
        subscription?.unsubscribe()
        subscription = nil
        observerContinuation?.finish()
        observerContinuation = nil
        observerStreamTask?.cancel()
        observerStreamTask = nil
        startTask = nil
        try? await engine.shutdown()
    }

    public func handleSurfaceFocused() {
        refreshSystemIntegrationStatuses()
        Task {
            _ = try? await engine.notifyWindowFocused()
        }
    }

    // MARK: - Core Snapshot & Zero-Duplication Querying

    private func handleCoreEvent(_ event: FfiStateEvent) {
        switch event {
        case .newNotificationsArrived(_, let arriving):
            // Refresh snapshot & account index BEFORE delivering banners so newly added accounts resolve capabilities cleanly.
            refreshSnapshotFromCore()
            notificationsDelivery.deliverNewNotifications(
                arriving,
                language: effectiveLanguage,
                showSystemAlert: config.platform.showNotifications,
                playSound: config.platform.playSound,
                volume: config.platform.notificationVolume,
                doneSemanticsForAccount: { [weak self] aid in
                    self?.accountsById[aid]?.capabilities.doneSemantics
                }
            )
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
        self.localAccountFilters = pendingLocalAccountFilters ?? engine.localAccountFilters()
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
        for bucket in snapshot.accountNotifications {
            bucketMap[bucket.accountId] = bucket
        }
        bucketsByAccountId = bucketMap
        availableContainers = engine.containerSummaries()

        var failMap: [String: FfiActionFailure] = [:]
        failMap.reserveCapacity(snapshot.actionFailures.count)
        for fail in snapshot.actionFailures {
            failMap["\(fail.accountId):\(fail.notificationId)"] = fail
        }
        actionFailuresByKey = failMap

        var unreadMap: [String: Int] = [:]
        unreadMap.reserveCapacity(snapshot.perAccountUnread.count)
        for entry in snapshot.perAccountUnread {
            unreadMap[entry.key] = Int(entry.count)
        }
        perAccountUnreadById = unreadMap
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
        var repository: String? = nil
        var categorySlug: String? = (activeCategory == .all || activeCategory == .unread)
            ? nil
            : activeCategory.rawValue

        switch sidebarSelection {
        case .inbox:
            break
        case .unread:
            unreadOnly = true
        case .reviewRequests:
            categorySlug = "reviews"
        case .mentions:
            categorySlug = "mentions"
        case .alerts:
            categorySlug = "alerts"
        case .tasks:
            categorySlug = "tasks"
        case .feeds:
            categorySlug = "feeds"
        case .account(let aid):
            queryAccountIds = [aid]
        case .container(let aid, let fullName):
            queryAccountIds = [aid]
            repository = fullName
        }

        let sortOrder: String = switch config.ui.groupBy {
        case "DATE": "updated_desc"
        case "URGENCY": "urgency_then_updated"
        default: "stabilized"
        }

        let params = FfiQueryParams(
            searchQuery: trimmed.isEmpty ? nil : trimmed,
            accountIds: queryAccountIds,
            unreadOnly: unreadOnly,
            reasons: [],
            forges: [],
            sourceCategories: [],
            urgencies: [],
            repository: repository,
            category: categorySlug,
            groupBy: config.ui.groupBy,
            sortOrder: sortOrder,
            applyAccountFilter: true,
            deduplicateByUrl: false,
            limit: nil
        )

        let decorate = screenshotDemoNotificationDecorator
        if config.ui.groupBy == "DATE" {
            let rawResults = (try? engine.queryNotifications(params: params)) ?? []
            self.visibleNotifications = decorate.map { fn in rawResults.map(fn) } ?? rawResults
            self.groupedVisibleSections = []
        } else {
            let coreGroups = (try? engine.queryGroups(params: params)) ?? []
            let sections = coreGroups.map { group -> RepoNotificationSection in
                if let decorate {
                    var decorated = group
                    decorated.notifications = group.notifications.map(decorate)
                    return RepoNotificationSection(group: decorated)
                }
                return RepoNotificationSection(group: group)
            }
            self.groupedVisibleSections = sections
            self.visibleNotifications = sections.flatMap(\.notifications)
        }
        let results = self.visibleNotifications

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
    /// Supports all 5 Rust Core grouping modes (`REPOSITORY`, `DATE`, `ACCOUNT`, `SOURCE_CATEGORY`, `URGENCY`).
    public func requeryPopoverNotifications(preserveAdjacentSelection: Bool = true) {
        let previousItems = self.popoverItems
        let previousSelectedIndex = popoverSelectedKey.flatMap { key in
            previousItems.firstIndex(where: { $0.compositeKey == key })
        }

        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        let groupBy = config.ui.groupBy
        let sortOrder: String = switch groupBy {
        case "DATE": "updated_desc"
        case "URGENCY": "urgency_then_updated"
        default: "stabilized"
        }
        let params = FfiQueryParams(
            searchQuery: trimmed.isEmpty ? nil : trimmed,
            accountIds: localAccountFilters,
            unreadOnly: popoverScope == .unread ? true : nil,
            reasons: [],
            forges: [],
            sourceCategories: [],
            urgencies: [],
            repository: nil,
            category: popoverScope == .reviews ? "reviews" : nil,
            groupBy: groupBy,
            sortOrder: sortOrder,
            applyAccountFilter: true,
            deduplicateByUrl: false,
            limit: nil
        )

        let decorate = screenshotDemoNotificationDecorator
        let mappedGroups: [RepoNotificationSection]
        let results: [FfiNotification]
        if groupBy == "DATE" {
            mappedGroups = []
            let rawResults = (try? engine.queryNotifications(params: params)) ?? []
            results = decorate.map { fn in rawResults.map(fn) } ?? rawResults
        } else {
            let coreGroups = (try? engine.queryGroups(params: params)) ?? []
            mappedGroups = coreGroups.map { group -> RepoNotificationSection in
                if let decorate {
                    var decorated = group
                    decorated.notifications = group.notifications.map(decorate)
                    return RepoNotificationSection(group: decorated)
                }
                return RepoNotificationSection(group: group)
            }
            results = mappedGroups.flatMap(\.notifications)
        }
        self.popoverItems = results
        self.popoverGroups = mappedGroups

        let groupedByAccount = Dictionary(grouping: results, by: \.accountId)
        let repoSectionsByAccount = Dictionary(
            grouping: groupBy == "REPOSITORY" ? self.popoverGroups : [],
            by: { $0.accountId ?? "" }
        )
        var sections: [AccountPopoverSection] = []
        sections.reserveCapacity(snapshot.accounts.count)
        for account in snapshot.accounts {
            let acctItems = groupedByAccount[account.id] ?? []
            let bucketErr = bucketsByAccountId[account.id]?.error
            guard !acctItems.isEmpty || bucketErr != nil else { continue }
            let repos = groupBy == "REPOSITORY" ? (repoSectionsByAccount[account.id] ?? []) : []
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
