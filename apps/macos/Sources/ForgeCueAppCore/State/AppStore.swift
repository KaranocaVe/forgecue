import AppKit
import ForgeCueFFI
import Foundation
import Observation
import SwiftUI

/// Sidebar destinations in the full native macOS Inbox window (`NavigationSplitView`).
public enum SidebarDestination: Hashable, Sendable {
    case inbox
    case unread
    case reviewRequests
    case mentions
    case assigned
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
        case .reviews: return "arrow.triangle.pull"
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
        case .filters: return "line.3.horizontal.decrease.circle"
        case .accounts: return "person.crop.circle"
        case .advanced: return "wrench.and.screwdriver"
        }
    }

    public func title(language: AppLanguage) -> String {
        L10n.t("settings.pane.\(rawValue)", language: language)
    }
}

/// Central `@Observable @MainActor` state bridge connecting pure SwiftUI scenes
/// (`MenuBarExtra`, `Window("inbox")`, `Settings`, `Commands`) to Rust Core (`FfiEngine`).
///
/// Strictly contains ZERO notification business logic: sync scheduling, filtering,
/// sorting, retry, token storage, and persistence live exclusively inside Rust Core.
@Observable
@MainActor
public final class AppStore {
    public private(set) var snapshot: FfiStateSnapshot
    public private(set) var config: AppConfigModel
    public private(set) var facetCounts: FacetCountsModel
    public private(set) var localAccountFilters: [String] = []
    public private(set) var visibleNotifications: [FfiNotification] = []
    public private(set) var syncProgress: FfiSyncProgress = .init(
        inProgress: false,
        completedAccounts: 0,
        totalAccounts: 0
    )

    // View & navigation state
    public var searchText: String = "" {
        didSet { requeryVisibleNotifications() }
    }
    public var sidebarSelection: SidebarDestination = .inbox {
        didSet {
            if sidebarSelection != .inbox && activeCategory != .all {
                activeCategory = .all
            }
            requeryVisibleNotifications()
        }
    }
    public var activeCategory: InboxCategory = .all {
        didSet { requeryVisibleNotifications() }
    }
    public var popoverScope: PopoverScope = .all
    public var selectedSettingsPane: SettingsPane = .general
    public var selectedNotificationKey: String?
    public var expandedPopoverNotificationKey: String?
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

    // SwiftUI Scene action hooks (registered by ForgeCueApp scenes)
    public var onToggleMenuBarPopover: (() -> Void)?
    public var onOpenMainWindow: (() -> Void)?
    public var onOpenSettings: ((SettingsPane?) -> Void)?

    private let engine: FfiEngine
    private var subscription: FfiSubscription?
    private let notificationsDelivery = NativeNotificationDelivery()
    private let lifecycleBridge = SystemLifecycleBridge()
    private let hotKeyManager = GlobalHotKeyManager()
    private var activeDeviceFlowCancel: FfiCancelToken?

    public init(engine: FfiEngine) {
        self.engine = engine
        self.snapshot = engine.snapshot()
        self.config = AppConfigModel.decode(from: engine.getConfigJson())
        self.facetCounts = FacetCountsModel.decode(from: engine.facetCountsJson())
        self.localAccountFilters = engine.localAccountFilters()
        self.loginItemStatus = LoginItemController.currentStatus()
        self.requeryVisibleNotifications()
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
    }

    public var mentionsCount: Int {
        (facetCounts.reasons["mention"] ?? 0)
            + (facetCounts.reasons["team_mention"] ?? 0)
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

    public var availableRepositories: [(name: String, count: Int)] {
        var counts: [String: Int] = [:]
        var order: [String] = []
        for bucket in snapshot.accountNotifications {
            for n in bucket.notifications {
                if counts[n.repoFullName] == nil {
                    order.append(n.repoFullName)
                }
                counts[n.repoFullName, default: 0] += 1
            }
        }
        return order.map { ($0, counts[$0] ?? 0) }
    }

    public func account(for id: String) -> FfiAccount? {
        snapshot.accounts.first(where: { $0.id == id })
    }

    public func actionFailure(for compositeKey: String) -> FfiActionFailure? {
        snapshot.actionFailures.first(where: { "\($0.accountId):\($0.notificationId)" == compositeKey })
    }

    /// Apple Mail-style window toolbar subtitle (e.g., "12 notifications, 5 unread" or "Filtered · 3 notifications").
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

    // MARK: - Engine Lifecycle

    public func start() async {
        let observer = CoreEventObserverBridge { [weak self] event in
            Task { @MainActor in
                self?.handleCoreEvent(event)
            }
        } onProgress: { [weak self] progress in
            Task { @MainActor in
                self?.syncProgress = progress
            }
        } onResync: { [weak self] _ in
            Task { @MainActor in
                self?.refreshSnapshotFromCore()
            }
        }

        do {
            let sub = try await engine.subscribe(observer: observer)
            self.subscription = sub
            self.snapshot = sub.initialSnapshot()
            try await engine.start()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }

        notificationsDelivery.configure(
            language: effectiveLanguage,
            onMarkAsRead: { [weak self] aid, nid in
                Task { @MainActor in await self?.markAsRead(accountId: aid, ids: [nid]) }
            },
            onMarkAsDone: { [weak self] aid, nid in
                Task { @MainActor in await self?.markAsDone(accountId: aid, ids: [nid]) }
            },
            onOpenNotification: { [weak self] aid, nid in
                Task { @MainActor in await self?.openNotification(accountId: aid, notificationId: nid) }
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

        syncGlobalShortcut()
        refreshSnapshotFromCore()
    }

    public func shutdown() async {
        activeDeviceFlowCancel?.cancel()
        hotKeyManager.unregister()
        lifecycleBridge.stop()
        notificationsDelivery.removeAll()
        subscription?.unsubscribe()
        subscription = nil
        try? await engine.shutdown()
    }

    public func handleSurfaceFocused() {
        loginItemStatus = LoginItemController.currentStatus()
        Task {
            _ = try? await engine.notifyWindowFocused()
        }
    }

    // MARK: - Core Snapshot & Querying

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
            self.config = AppConfigModel.decode(from: engine.getConfigJson())
            syncGlobalShortcut()
            refreshSnapshotFromCore()
        default:
            refreshSnapshotFromCore()
        }
    }

    public func refreshSnapshotFromCore() {
        self.snapshot = engine.snapshot()
        self.facetCounts = FacetCountsModel.decode(from: engine.facetCountsJson())
        self.localAccountFilters = engine.localAccountFilters()
        self.requeryVisibleNotifications()
    }

    /// Query visible notifications via Rust Core (`FfiEngine.queryNotifications`),
    /// applying the active Main Window sidebar destination and Apple Mail category pill.
    public func requeryVisibleNotifications() {
        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)

        var queryAccountIds = localAccountFilters
        var unreadOnly: Bool? = (activeCategory == .unread) ? true : nil
        var queryText: String? = trimmed.isEmpty ? nil : trimmed

        switch sidebarSelection {
        case .inbox:
            break
        case .unread:
            unreadOnly = true
        case .account(let aid):
            queryAccountIds = [aid]
        case .repository(let repoFullName):
            let repoToken = "repo:\(repoFullName)"
            queryText = queryText.map { "\($0) \(repoToken)" } ?? repoToken
        case .reviewRequests, .mentions, .assigned:
            break
        }

        var results = engine.queryNotifications(
            params: FfiQueryParams(
                searchQuery: queryText,
                accountIds: queryAccountIds,
                unreadOnly: unreadOnly,
                sortOrder: config.ui.groupBy == "DATE" ? "updated_desc" : "stabilized",
                applyAccountFilter: true,
                limit: nil
            )
        )

        switch sidebarSelection {
        case .reviewRequests:
            results = results.filter { $0.reason == "review_requested" || $0.reason == "approval_requested" }
        case .mentions:
            results = results.filter { $0.reason == "mention" || $0.reason == "team_mention" }
        case .assigned:
            results = results.filter { $0.reason == "assign" }
        default:
            break
        }

        switch activeCategory {
        case .all, .unread:
            break
        case .reviews:
            results = results.filter {
                $0.reason == "review_requested" || $0.reason == "approval_requested" || $0.reviewDecision != nil
            }
        case .mentions:
            results = results.filter { $0.reason == "mention" || $0.reason == "team_mention" }
        case .checks:
            results = results.filter {
                $0.reason == "ci_activity"
                    || $0.reason == "security_alert"
                    || $0.subjectType == "CheckSuite"
                    || $0.subjectType == "WorkflowRun"
                    || $0.subjectType == "RepositoryVulnerabilityAlert"
                    || $0.subjectType == "RepositoryDependabotAlertsThread"
                    || $0.subjectType == "RepositoryAdvisory"
                    || $0.checksFailed > 0
                    || $0.checksStatus == "failure"
                    || $0.checksStatus == "pending"
            }
        }

        self.visibleNotifications = results

        if let sel = selectedNotificationKey,
           !results.contains(where: { $0.compositeKey == sel })
        {
            selectedNotificationKey = nil
        }
        if let exp = expandedPopoverNotificationKey,
           !results.contains(where: { $0.compositeKey == exp })
        {
            expandedPopoverNotificationKey = nil
        }
    }

    /// Query notifications for the Menu Bar Window, applying its lightweight scope segment.
    public func popoverNotifications() -> [FfiNotification] {
        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        var results = engine.queryNotifications(
            params: FfiQueryParams(
                searchQuery: trimmed.isEmpty ? nil : trimmed,
                accountIds: localAccountFilters,
                unreadOnly: popoverScope == .unread ? true : nil,
                sortOrder: config.ui.groupBy == "DATE" ? "updated_desc" : "stabilized",
                applyAccountFilter: true,
                limit: nil
            )
        )
        if popoverScope == .reviews {
            results = results.filter { $0.reason == "review_requested" || $0.reason == "approval_requested" }
        }
        return results
    }

    // MARK: - Notification Actions

    public func refreshNow(force: Bool = true) async {
        lastErrorMessage = nil
        dismissedSsoBanner = false
        do {
            self.snapshot = try await engine.refresh(force: force, cancel: nil)
            self.facetCounts = FacetCountsModel.decode(from: engine.facetCountsJson())
            self.requeryVisibleNotifications()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func markAsRead(accountId: String, ids: [String]) async {
        do {
            let report = try await engine.markAsRead(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                self.lastErrorMessage = L10n.errorDescription(err.kind, language: effectiveLanguage)
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func markAsDone(accountId: String, ids: [String]) async {
        do {
            let report = try await engine.markAsDone(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                self.lastErrorMessage = L10n.errorDescription(err.kind, language: effectiveLanguage)
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func markRepository(accountId: String, repoFullName: String, asDone: Bool) async {
        do {
            _ = try await engine.markRepository(
                accountId: accountId,
                repositoryFullName: repoFullName,
                asDone: asDone,
                cancel: nil
            )
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func markAllRead() async {
        do {
            _ = try await engine.markAll(asDone: false, cancel: nil)
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func unsubscribe(accountId: String, notificationId: String) async {
        do {
            try await engine.unsubscribe(accountId: accountId, notificationId: notificationId, cancel: nil)
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func openNotification(accountId: String, notificationId: String) async {
        do {
            // Core resolves the referrer-tagged URL, opens it via SystemUrlOpener honoring
            // `openLinks` (foreground/background), and marks it read/done per settings.
            _ = try await engine.openNotification(
                accountId: accountId,
                notificationId: notificationId,
                cancel: nil
            )
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func copyShareableLink(accountId: String, notificationId: String) async {
        do {
            let link = try await engine.resolveNotificationUrl(
                accountId: accountId,
                notificationId: notificationId,
                shareable: true,
                cancel: nil
            )
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(link, forType: .string)
            showTransientStatus(L10n.t("status.link_copied", language: effectiveLanguage))
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func openExternalUrl(_ raw: String) {
        guard let url = URL(string: raw),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http"
        else { return }
        let openConfig = NSWorkspace.OpenConfiguration()
        openConfig.activates = (config.platform.openLinks.uppercased() != "BACKGROUND")
        NSWorkspace.shared.open(url, configuration: openConfig)
    }

    // Selected-notification command helpers (called by SwiftUI Commands & Toolbar)

    public func openSelectedNotification() {
        guard let item = selectedNotification else { return }
        Task { await openNotification(accountId: item.accountId, notificationId: item.id) }
    }

    public func copySelectedNotificationLink() {
        guard let item = selectedNotification else { return }
        Task { await copyShareableLink(accountId: item.accountId, notificationId: item.id) }
    }

    public func markSelectedAsRead() {
        guard let item = selectedNotification, item.unread else { return }
        Task { await markAsRead(accountId: item.accountId, ids: [item.id]) }
    }

    public func markSelectedAsDone() {
        guard let item = selectedNotification,
              item.unread,
              account(for: item.accountId)?.capabilities.markAsDone == true
        else { return }
        Task { await markAsDone(accountId: item.accountId, ids: [item.id]) }
    }

    public func unsubscribeSelected() {
        guard let item = selectedNotification,
              account(for: item.accountId)?.capabilities.unsubscribeThread == true
        else { return }
        Task { await unsubscribe(accountId: item.accountId, notificationId: item.id) }
    }

    // MARK: - Accounts & Authentication

    public func addAccountPAT(
        forge: String,
        hostname: String,
        token: String,
        username: String?
    ) async throws {
        _ = try await engine.addAccountPat(
            forge: forge,
            hostname: hostname,
            token: token,
            username: username?.isEmpty == true ? nil : username,
            cancel: nil
        )
        presentingAddAccountForge = nil
        addAccountSheetHost = nil
        await refreshNow(force: true)
    }

    public func discoverGitHubCliAccounts(hostname: String) async throws -> [FfiGhCliAccount] {
        try await engine.discoverGithubCliAccounts(hostname: hostname, cancel: nil)
    }

    public func addGitHubCliAccount(
        hostname: String,
        kind: String?,
        login: String?
    ) async throws {
        _ = try await engine.addAccountGithubCli(
            hostname: hostname,
            identityKind: kind,
            cliLogin: login,
            cancel: nil
        )
        presentingAddAccountForge = nil
        addAccountSheetHost = nil
        await refreshNow(force: true)
    }

    public func startGitHubDeviceFlow(
        hostname: String,
        clientId: String,
        fullScopes: Bool
    ) async throws {
        activeDeviceFlowCancel?.cancel()
        let cancel = FfiCancelToken()
        activeDeviceFlowCancel = cancel
        let session = try await engine.startGithubDeviceFlow(
            hostname: hostname,
            clientId: clientId,
            fullScopes: fullScopes,
            cancel: cancel
        )
        self.activeDeviceFlow = session
        self.deviceFlowPolling = true

        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(session.userCode, forType: .string)
        openExternalUrl(session.verificationUri)

        Task { @MainActor [weak self] in
            await self?.pollDeviceFlowLoop(session: session, cancel: cancel)
        }
    }

    public func cancelDeviceFlow() {
        activeDeviceFlowCancel?.cancel()
        activeDeviceFlow = nil
        deviceFlowPolling = false
    }

    private func pollDeviceFlowLoop(session: FfiDeviceFlowSession, cancel: FfiCancelToken) async {
        var current = session
        var delaySecs = max(5, session.intervalSecs)
        while !cancel.isCancelled() {
            try? await Task.sleep(for: .seconds(delaySecs))
            if cancel.isCancelled() { break }
            do {
                let res = try await engine.pollGithubDeviceFlow(
                    session: current,
                    isCustomApp: true,
                    cancel: cancel
                )
                if res.authorized {
                    self.activeDeviceFlow = nil
                    self.deviceFlowPolling = false
                    self.presentingAddAccountForge = nil
                    self.addAccountSheetHost = nil
                    await self.refreshNow(force: true)
                    return
                }
                delaySecs = max(5, res.nextIntervalSecs)
                current = FfiDeviceFlowSession(
                    hostname: current.hostname,
                    clientId: current.clientId,
                    deviceCode: current.deviceCode,
                    userCode: current.userCode,
                    verificationUri: current.verificationUri,
                    intervalSecs: delaySecs,
                    expiresAtIso: current.expiresAtIso
                )
            } catch {
                self.deviceFlowPolling = false
                self.lastErrorMessage = error.localizedDescription
                return
            }
        }
    }

    public func removeAccount(_ accountId: String) async {
        _ = try? await engine.removeAccount(accountId: accountId)
        if case .account(let aid) = sidebarSelection, aid == accountId {
            sidebarSelection = .inbox
        }
        refreshSnapshotFromCore()
    }

    public func setPrimaryAccount(_ accountId: String) async {
        try? await engine.setPrimaryAccount(accountId: accountId)
        refreshSnapshotFromCore()
    }

    public func refreshAccountMetadata(_ accountId: String) async {
        do {
            _ = try await engine.refreshAccountMetadata(accountId: accountId, cancel: nil)
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func openAccountWebShortcut(_ kind: String, accountId: String? = nil) {
        let targetId = accountId ?? primaryAccount?.id
        guard let targetId, let urls = try? engine.accountWebUrls(accountId: targetId) else { return }
        let raw: String
        switch kind {
        case "issues": raw = urls.issues
        case "pulls": raw = urls.pullRequests
        case "notifications": raw = urls.notifications
        case "settings": raw = urls.settings
        case "pat": raw = urls.patSettings
        default: raw = urls.profile
        }
        openExternalUrl(raw)
    }

    // MARK: - Configuration & Filters

    public func updateConfig(_ mutate: (inout AppConfigModel) -> Void) {
        var next = self.config
        mutate(&next)
        do {
            let saved = try engine.updateConfigJson(jsonStr: next.encodePretty())
            self.config = AppConfigModel.decode(from: saved)
            syncGlobalShortcut()
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func toggleParticipating() {
        updateConfig { $0.settings.participating.toggle() }
        Task { await refreshNow(force: true) }
    }

    public func addSearchToken(raw: String, exclude: Bool) -> String? {
        do {
            let canonical = try engine.validateSearchToken(raw: raw)
            updateConfig { cfg in
                if exclude {
                    if !cfg.filters.excludeSearchTokens.contains(canonical) {
                        cfg.filters.excludeSearchTokens.append(canonical)
                    }
                } else {
                    if !cfg.filters.includeSearchTokens.contains(canonical) {
                        cfg.filters.includeSearchTokens.append(canonical)
                    }
                }
            }
            return nil
        } catch {
            return error.localizedDescription
        }
    }

    public func toggleLocalAccountFilter(_ accountId: String) {
        var next = localAccountFilters
        if let idx = next.firstIndex(of: accountId) {
            next.remove(at: idx)
        } else {
            next.append(accountId)
        }
        Task {
            try? await engine.setLocalAccountFilters(accountIds: next)
            refreshSnapshotFromCore()
        }
    }

    public func clearAllFilters() {
        searchText = ""
        sidebarSelection = .inbox
        activeCategory = .all
        popoverScope = .all
        updateConfig { $0.filters = PortableFiltersModel() }
        Task {
            try? await engine.setLocalAccountFilters(accountIds: [])
            refreshSnapshotFromCore()
        }
    }

    public func configFilePath() -> String {
        engine.configPath()
    }

    public func reloadConfig() {
        let json = engine.reloadConfigJson()
        self.config = AppConfigModel.decode(from: json)
        refreshSnapshotFromCore()
        showTransientStatus(L10n.t("status.config_reloaded", language: effectiveLanguage))
    }

    public func importGitifyConfig(path: String) {
        do {
            let warnings = try engine.importGitifyConfig(path: path)
            self.config = AppConfigModel.decode(from: engine.getConfigJson())
            refreshSnapshotFromCore()
            if warnings.isEmpty {
                showTransientStatus(L10n.t("status.gitify_imported", language: effectiveLanguage))
            } else {
                showTransientStatus(L10n.f("status.gitify_imported_warnings", language: effectiveLanguage, warnings.count))
            }
        } catch {
            self.lastErrorMessage = error.localizedDescription
        }
    }

    public func resetSettings() {
        if let json = try? engine.resetSettings() {
            self.config = AppConfigModel.decode(from: json)
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.settings_reset", language: effectiveLanguage))
        }
    }

    public func resetConfigFile() {
        if let json = try? engine.resetConfigFile() {
            self.config = AppConfigModel.decode(from: json)
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.config_reset", language: effectiveLanguage))
        }
    }

    public func fullReset() async {
        try? await engine.fullReset()
        self.config = AppConfigModel.decode(from: engine.getConfigJson())
        notificationsDelivery.removeAll()
        sidebarSelection = .inbox
        activeCategory = .all
        popoverScope = .all
        selectedNotificationKey = nil
        refreshSnapshotFromCore()
    }

    public func sendTestNotification() {
        notificationsDelivery.sendTestNotification(
            language: effectiveLanguage,
            playSound: config.platform.playSound,
            volume: config.platform.notificationVolume
        )
    }

    public func toggleLaunchAtLogin(_ enabled: Bool) {
        do {
            try LoginItemController.setEnabled(enabled)
            loginItemStatus = LoginItemController.currentStatus()
        } catch {
            lastErrorMessage = error.localizedDescription
        }
    }

    public func focusSearchField() {
        searchFocusRequestToken &+= 1
    }

    private func syncGlobalShortcut() {
        guard config.platform.keyboardShortcut else {
            hotKeyManager.unregister()
            globalShortcutConflict = false
            return
        }
        guard Bundle.main.bundleURL.pathExtension == "app" else { return }
        let ok = hotKeyManager.register(accelerator: config.platform.openShortcut) { [weak self] in
            self?.onToggleMenuBarPopover?()
        }
        globalShortcutConflict = !ok
    }

    public func showTransientStatus(_ message: String) {
        transientStatusMessage = message
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(2.5))
            if transientStatusMessage == message {
                transientStatusMessage = nil
            }
        }
    }
}

private final class CoreEventObserverBridge: FfiEventObserver, @unchecked Sendable {
    private let onEventClosure: @Sendable (FfiStateEvent) -> Void
    private let onProgressClosure: @Sendable (FfiSyncProgress) -> Void
    private let onResyncClosure: @Sendable (UInt64) -> Void

    init(
        onEvent: @escaping @Sendable (FfiStateEvent) -> Void,
        onProgress: @escaping @Sendable (FfiSyncProgress) -> Void,
        onResync: @escaping @Sendable (UInt64) -> Void
    ) {
        self.onEventClosure = onEvent
        self.onProgressClosure = onProgress
        self.onResyncClosure = onResync
    }

    func onEvent(event: FfiStateEvent) {
        onEventClosure(event)
    }

    func onProgress(progress: FfiSyncProgress) {
        onProgressClosure(progress)
    }

    func onResyncRequired(latestRevision: UInt64) {
        onResyncClosure(latestRevision)
    }
}
