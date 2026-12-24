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

/// Fixed macOS Settings window panes (`settings.md › Desktop (macOS)`).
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

/// Central `@Observable @MainActor` state bridge connecting native macOS surfaces
/// (Menu Bar Popover, Resizable Main Window, Preferences Settings Window, Main Menu)
/// to Rust Core (`FfiEngine`).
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
        didSet { requeryVisibleNotifications() }
    }
    public var selectedNotificationKey: String?
    public var expandedPopoverNotificationKey: String?
    public var collapsedAccountIds: Set<String> = []
    public var collapsedRepoKeys: Set<String> = []

    // Feedback & ephemeral UI state
    public var transientStatusMessage: String?
    public var lastErrorMessage: String?
    public var globalShortcutConflict: Bool = false
    public var loginItemStatus: LoginItemController.Status = .unavailable
    public var searchFocusRequestToken: Int = 0

    // Add Account modal sheet & OAuth Device Flow state
    public var presentingAddAccountForge: String?
    public var activeDeviceFlow: FfiDeviceFlowSession?
    public var deviceFlowPolling: Bool = false

    // Window & shell coordinator callbacks (owned by AppKit controllers)
    public var onMenuBarNeedsUpdate: ((PresentationMapping.MenuBarPresentation) -> Void)?
    public var onTogglePopover: (() -> Void)?
    public var onShowPopover: (() -> Void)?
    public var onOpenMainWindow: (() -> Void)?
    public var onOpenSettings: ((SettingsPane?) -> Void)?
    public var onMainMenuNeedsUpdate: (() -> Void)?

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
            || !searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    public var activeFilterCount: Int {
        config.filters.activeCount + localAccountFilters.count
    }

    public var menuBarPresentation: PresentationMapping.MenuBarPresentation {
        PresentationMapping.menuBarPresentation(
            status: snapshot.status,
            isOnline: snapshot.isOnline,
            totalCount: snapshot.totalCount,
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
                self?.onShowPopover?()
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
        self.onMenuBarNeedsUpdate?(menuBarPresentation)
        self.onMainMenuNeedsUpdate?()
    }

    /// Query visible notifications via Rust Core (`FfiEngine.queryNotifications`),
    /// applying the current Main Window sidebar destination view lens when active.
    public func requeryVisibleNotifications() {
        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)

        var queryAccountIds = localAccountFilters
        var unreadOnly: Bool? = nil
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

        // Sidebar smart-view reason slices (pure presentation lens over Core's filtered result)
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

    /// Query notifications specifically for the Menu Bar Popover (unscoped by Main Window sidebar selection).
    public func popoverNotifications() -> [FfiNotification] {
        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        return engine.queryNotifications(
            params: FfiQueryParams(
                searchQuery: trimmed.isEmpty ? nil : trimmed,
                accountIds: localAccountFilters,
                unreadOnly: nil,
                sortOrder: config.ui.groupBy == "DATE" ? "updated_desc" : "stabilized",
                applyAccountFilter: true,
                limit: nil
            )
        )
    }

    // MARK: - Notification Actions

    public func refreshNow(force: Bool = true) async {
        lastErrorMessage = nil
        do {
            self.snapshot = try await engine.refresh(force: force, cancel: nil)
            self.facetCounts = FacetCountsModel.decode(from: engine.facetCountsJson())
            self.requeryVisibleNotifications()
            self.onMenuBarNeedsUpdate?(menuBarPresentation)
            self.onMainMenuNeedsUpdate?()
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
            let link = try await engine.openNotification(
                accountId: accountId,
                notificationId: notificationId,
                cancel: nil
            )
            openExternalUrl(link)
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

    // Selected-notification command helpers (called by Main Menu & keyboard shortcuts)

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
        let targetId = accountId ?? snapshot.accounts.first?.id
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
            self?.onTogglePopover?()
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
