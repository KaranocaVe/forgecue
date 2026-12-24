import AppKit
import ForgeCueFFI
import Foundation
import Observation
import SwiftUI

public enum AppRoute: Hashable, Sendable {
    case inbox
    case filters
    case accounts
    case accountScopes(String)
    case settings
    case login(String) // forge id: "github", "gitea", "bitbucket", "gitlab"
}

/// Central `@Observable @MainActor` state bridge connecting SwiftUI views to `FfiEngine`.
///
/// Strictly contains ZERO notification business logic: all filtering, sorting, sync,
/// retry, and persistence happen inside Rust Core via `ForgeCueFFI`.
@Observable
@MainActor
public final class AppModel {
    public private(set) var snapshot: FfiStateSnapshot
    public private(set) var config: AppConfigModel
    public private(set) var localAccountFilters: [String] = []
    public private(set) var filteredNotifications: [FfiNotification] = []
    public private(set) var syncProgress: FfiSyncProgress = .init(
        inProgress: false,
        completedAccounts: 0,
        totalAccounts: 0
    )

    public var route: AppRoute = .inbox
    public var searchText: String = "" {
        didSet { requeryVisibleNotifications() }
    }
    public var collapsedAccountIds: Set<String> = []
    public var collapsedRepoKeys: Set<String> = []
    public var hoveredNotification: (accountId: String, notificationId: String)?
    public var toastMessage: String?
    public var lastErrorBanner: String?
    public var globalShortcutFailed: Bool = false
    public var loginItemStatus: LoginItemController.Status = .unavailable

    // Device Flow UI state
    public var activeDeviceFlow: FfiDeviceFlowSession?
    public var deviceFlowPolling: Bool = false

    private let engine: FfiEngine
    private var subscription: FfiSubscription?
    private let notificationsDelivery = NativeNotificationDelivery()
    private let lifecycleBridge = SystemLifecycleBridge()
    private let hotKeyManager = GlobalHotKeyManager()
    private var activeDeviceFlowCancel: FfiCancelToken?
    private var onMenuBarNeedsUpdate: ((PresentationMapping.MenuBarPresentation) -> Void)?
    private var onTogglePopover: (() -> Void)?
    private var onShowPopover: (() -> Void)?

    public init(engine: FfiEngine) {
        self.engine = engine
        self.snapshot = engine.snapshot()
        self.config = AppConfigModel.decode(from: engine.getConfigJson())
        self.localAccountFilters = engine.localAccountFilters()
        self.loginItemStatus = LoginItemController.currentStatus()
        self.requeryVisibleNotifications()
    }

    public var effectiveLanguage: AppLanguage {
        AppLanguage.resolveEffective(preference: config.ui.language)
    }

    public var useGlassDesign: Bool {
        config.ui.designLanguage.lowercased() == "glass"
    }

    public var preferredColorScheme: ColorScheme? {
        switch config.ui.theme.uppercased() {
        case let t where t.hasPrefix("LIGHT"): return .light
        case let t where t.hasPrefix("DARK"): return .dark
        default: return nil
        }
    }

    public var hasActiveFilters: Bool {
        config.filters.hasActivePortableFilters
            || !localAccountFilters.isEmpty
            || !searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    public var menuBarPresentation: PresentationMapping.MenuBarPresentation {
        PresentationMapping.menuBarPresentation(
            status: snapshot.status,
            isOnline: snapshot.isOnline,
            totalCount: snapshot.totalCount,
            showCount: config.platform.showNotificationsCountInTray,
            useUnreadActiveIcon: config.platform.useUnreadActiveIcon
        )
    }

    public func attachMenuBarCallbacks(
        onMenuBarUpdate: @escaping (PresentationMapping.MenuBarPresentation) -> Void,
        onTogglePopover: @escaping () -> Void,
        onShowPopover: @escaping () -> Void
    ) {
        self.onMenuBarNeedsUpdate = onMenuBarUpdate
        self.onTogglePopover = onTogglePopover
        self.onShowPopover = onShowPopover
        onMenuBarUpdate(menuBarPresentation)
    }

    public func start() async {
        let observer = EventObserverBridge { [weak self] event in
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
            self.lastErrorBanner = error.localizedDescription
        }

        notificationsDelivery.configure(
            onMarkAsRead: { [weak self] aid, nid in
                Task { @MainActor in await self?.markAsRead(accountId: aid, ids: [nid]) }
            },
            onOpenNotification: { [weak self] aid, nid in
                Task { @MainActor in await self?.openNotification(accountId: aid, notificationId: nid) }
            },
            onShowWindow: { [weak self] in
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

    public func handleWindowFocused() {
        loginItemStatus = LoginItemController.currentStatus()
        Task {
            _ = try? await engine.notifyWindowFocused()
        }
    }

    // ---- Core Event Handling ----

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
        self.localAccountFilters = engine.localAccountFilters()
        self.requeryVisibleNotifications()
        self.onMenuBarNeedsUpdate?(menuBarPresentation)
    }

    public func requeryVisibleNotifications() {
        let trimmed = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        self.filteredNotifications = engine.queryNotifications(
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

    // ---- Notification Actions ----

    public func refreshNow(force: Bool = true) async {
        do {
            self.snapshot = try await engine.refresh(force: force, cancel: nil)
            self.requeryVisibleNotifications()
            self.onMenuBarNeedsUpdate?(menuBarPresentation)
        } catch {
            self.lastErrorBanner = error.localizedDescription
        }
    }

    public func markAsRead(accountId: String, ids: [String]) async {
        do {
            let report = try await engine.markAsRead(
                accountId: accountId,
                notificationIds: ids,
                cancel: nil
            )
            if let err = report.firstError {
                self.lastErrorBanner = L10n.errorDescription(err.kind, language: effectiveLanguage)
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorBanner = error.localizedDescription
        }
    }

    public func markAsDone(accountId: String, ids: [String]) async {
        do {
            let report = try await engine.markAsDone(
                accountId: accountId,
                notificationIds: ids,
                cancel: nil
            )
            if let err = report.firstError {
                self.lastErrorBanner = L10n.errorDescription(err.kind, language: effectiveLanguage)
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorBanner = error.localizedDescription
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
            self.lastErrorBanner = error.localizedDescription
        }
    }

    public func markAllRead() async {
        do {
            _ = try await engine.markAll(asDone: false, cancel: nil)
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorBanner = error.localizedDescription
        }
    }

    public func unsubscribe(accountId: String, notificationId: String) async {
        do {
            try await engine.unsubscribe(
                accountId: accountId,
                notificationId: notificationId,
                cancel: nil
            )
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorBanner = error.localizedDescription
        }
    }

    public func openNotification(accountId: String, notificationId: String) async {
        do {
            let link = try await engine.resolveNotificationUrl(
                accountId: accountId,
                notificationId: notificationId,
                shareable: false,
                cancel: nil
            )
            openExternalUrl(link)
            if config.settings.markAsDoneOnOpen {
                _ = try? await engine.markAsDone(accountId: accountId, notificationIds: [notificationId], cancel: nil)
            } else {
                _ = try? await engine.markAsRead(accountId: accountId, notificationIds: [notificationId], cancel: nil)
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorBanner = error.localizedDescription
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

    public func copyHoveredNotificationLink() {
        guard let target = hoveredNotification else { return }
        Task {
            await copyShareableLink(accountId: target.accountId, notificationId: target.notificationId)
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
            showToast(L10n.t("inbox.link_copied", language: effectiveLanguage))
        } catch {
            self.lastErrorBanner = error.localizedDescription
        }
    }

    // ---- Accounts & Auth ----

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
        route = .inbox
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
        route = .inbox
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
        if let uri = URL(string: session.verificationUri) {
            NSWorkspace.shared.open(uri)
        }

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
                    self.route = .inbox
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
                self.lastErrorBanner = error.localizedDescription
                return
            }
        }
    }

    public func removeAccount(_ accountId: String) async {
        _ = try? await engine.removeAccount(accountId: accountId)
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
            self.lastErrorBanner = error.localizedDescription
        }
    }

    public func openAccountShortcut(_ kind: String, accountId: String? = nil) {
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

    // ---- Config & Filters ----

    public func updateConfig(_ mutate: (inout AppConfigModel) -> Void) {
        var next = self.config
        mutate(&next)
        do {
            let saved = try engine.updateConfigJson(jsonStr: next.encodePretty())
            self.config = AppConfigModel.decode(from: saved)
            syncGlobalShortcut()
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorBanner = error.localizedDescription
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
    }

    public func importGitifyConfig(path: String) {
        do {
            let warnings = try engine.importGitifyConfig(path: path)
            self.config = AppConfigModel.decode(from: engine.getConfigJson())
            refreshSnapshotFromCore()
            showToast(warnings.isEmpty ? "Gitify settings imported" : "Imported with \(warnings.count) note(s)")
        } catch {
            self.lastErrorBanner = error.localizedDescription
        }
    }

    public func resetSettings() {
        if let json = try? engine.resetSettings() {
            self.config = AppConfigModel.decode(from: json)
            refreshSnapshotFromCore()
        }
    }

    public func resetConfigFile() {
        if let json = try? engine.resetConfigFile() {
            self.config = AppConfigModel.decode(from: json)
            refreshSnapshotFromCore()
        }
    }

    public func fullReset() async {
        try? await engine.fullReset()
        self.config = AppConfigModel.decode(from: engine.getConfigJson())
        notificationsDelivery.removeAll()
        refreshSnapshotFromCore()
        route = .inbox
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
            lastErrorBanner = error.localizedDescription
        }
    }

    public func handleKeyboardShortcut(_ key: Character) {
        let loggedIn = !snapshot.accounts.isEmpty
        switch key {
        case "h": route = .inbox
        case "n" where loggedIn: openAccountShortcut("notifications")
        case "w" where loggedIn: toggleParticipating()
        case "f" where loggedIn: route = (route == .filters) ? .inbox : .filters
        case "i" where loggedIn: openAccountShortcut("issues")
        case "p" where loggedIn: openAccountShortcut("pulls")
        case "r":
            route = .inbox
            Task { await refreshNow(force: true) }
        case "s" where loggedIn: route = (route == .settings) ? .inbox : .settings
        case "a" where loggedIn && route == .settings: route = .accounts
        case "q" where !loggedIn || route == .settings: NSApp.terminate(nil)
        default: break
        }
    }

    private func syncGlobalShortcut() {
        guard config.platform.keyboardShortcut else {
            hotKeyManager.unregister()
            globalShortcutFailed = false
            return
        }
        guard Bundle.main.bundleURL.pathExtension == "app" else { return }
        let ok = hotKeyManager.register(accelerator: config.platform.openShortcut) { [weak self] in
            self?.onTogglePopover?()
        }
        globalShortcutFailed = !ok
    }

    private func showToast(_ message: String) {
        toastMessage = message
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(2))
            if toastMessage == message {
                toastMessage = nil
            }
        }
    }
}

private final class EventObserverBridge: FfiEventObserver, @unchecked Sendable {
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
