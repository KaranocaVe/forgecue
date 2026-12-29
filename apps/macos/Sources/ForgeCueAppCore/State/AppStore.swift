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

struct PendingUndoableCommit {
    let id: UUID
    let actionName: String
    let hiddenKeys: Set<String>
    let task: Task<Void, Never>
    let executeNow: @MainActor () async -> Void
}

/// Central `@Observable @MainActor` state bridge connecting pure SwiftUI scenes
/// (`MenuBarExtra`, `Window("inbox")`, `Settings`, `Commands`) to Rust Core (`FfiEngine`).
///
/// Strictly contains ZERO notification business logic: sync scheduling, filtering,
/// sorting, grouping, retry, token storage, and persistence live exclusively inside Rust Core.
@Observable
@MainActor
public final class AppStore {
    private static let sidebarDefaultsKey = "forgecue.nav.sidebarSelection"
    private static let popoverScopeDefaultsKey = "forgecue.nav.popoverScope"
    private static let collapsedAccountsDefaultsKey = "forgecue.nav.collapsedAccountIds"
    private static let collapsedReposDefaultsKey = "forgecue.nav.collapsedRepoKeys"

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

    /// Periodic 60-second clock updated once per minute while running so relative timestamps stay live
    /// without creating per-row `TimelineView` wakeups.
    public internal(set) var relativeClockDate: Date = Date()

    // Pre-indexed O(1) lookup caches (rebuilt only on snapshot refresh)
    public internal(set) var accountsById: [String: FfiAccount] = [:]
    public internal(set) var bucketsByAccountId: [String: FfiAccountNotifications] = [:]
    public internal(set) var actionFailuresByKey: [String: FfiActionFailure] = [:]
    public internal(set) var perAccountUnreadById: [String: Int] = [:]

    // Optimistic in-flight & delayed-commit undo state
    public internal(set) var inFlightNotificationKeys: Set<String> = []
    public internal(set) var inFlightRepoKeys: Set<String> = []
    public internal(set) var isMarkingAllRead: Bool = false
    public internal(set) var pendingOptimisticHiddenKeys: Set<String> = []

    // Isolated per-surface search state (preventing Main Window <-> Popover cross-contamination)
    public var mainSearchText: String = "" {
        didSet {
            guard !suppressRequery, mainSearchText != oldValue else { return }
            scheduleDebouncedMainSearch()
        }
    }

    public var popoverSearchText: String = "" {
        didSet {
            guard !suppressRequery, popoverSearchText != oldValue else { return }
            scheduleDebouncedPopoverSearch()
        }
    }

    /// Compatibility shim mapped to `mainSearchText`.
    public var searchText: String {
        get { mainSearchText }
        set { mainSearchText = newValue }
    }

    public var mainSearchScope: InboxSearchScope = .currentView {
        didSet {
            if !suppressRequery && mainSearchScope != oldValue {
                requeryVisibleNotifications(preserveAdjacentSelection: false)
            }
        }
    }

    public var sidebarSelection: SidebarDestination = {
        if let raw = UserDefaults.standard.string(forKey: AppStore.sidebarDefaultsKey),
           let restored = SidebarDestination(persistenceKey: raw)
        {
            return restored
        }
        return .inbox
    }() {
        didSet {
            UserDefaults.standard.set(sidebarSelection.persistenceKey, forKey: Self.sidebarDefaultsKey)
            if !suppressRequery {
                if sidebarSelection != .inbox && activeCategory != .all {
                    suppressRequery = true
                    activeCategory = .all
                    suppressRequery = false
                }
                requeryVisibleNotifications(preserveAdjacentSelection: false)
                restoreOrSelectInitialMainItem()
            }
        }
    }

    public var activeCategory: InboxCategory = .all {
        didSet {
            if !suppressRequery {
                requeryVisibleNotifications(preserveAdjacentSelection: false)
                restoreOrSelectInitialMainItem()
            }
        }
    }

    public var popoverScope: PopoverScope = {
        if let raw = UserDefaults.standard.string(forKey: AppStore.popoverScopeDefaultsKey),
           let restored = PopoverScope(rawValue: raw)
        {
            return restored
        }
        return .all
    }() {
        didSet {
            UserDefaults.standard.set(popoverScope.rawValue, forKey: Self.popoverScopeDefaultsKey)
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

    /// Multi-selection state for the Main Window inbox list (`⌘`-click, `⇧`-click, `⌘A`).
    public var selectedNotificationKeys: Set<String> = [] {
        didSet {
            if selectedNotificationKeys.count == 1, let only = selectedNotificationKeys.first {
                lastSelectedByDestination[sidebarSelection] = only
            }
        }
    }

    /// Convenience single-selection view over `selectedNotificationKeys` (returns the single key when
    /// `count == 1`, or the first visible selected key). Setting replaces selection with 0 or 1 key.
    public var selectedNotificationKey: String? {
        get {
            if selectedNotificationKeys.count == 1 {
                return selectedNotificationKeys.first
            }
            return visibleNotifications.first(where: { selectedNotificationKeys.contains($0.compositeKey) })?.compositeKey
        }
        set {
            if let key = newValue {
                selectedNotificationKeys = [key]
            } else {
                selectedNotificationKeys = []
            }
        }
    }

    public var expandedPopoverNotificationKey: String?
    public var popoverSelectedKey: String?
    public var isMenuBarPopoverActive: Bool = false

    public var collapsedAccountIds: Set<String> = Set(
        UserDefaults.standard.stringArray(forKey: AppStore.collapsedAccountsDefaultsKey) ?? []
    ) {
        didSet {
            UserDefaults.standard.set(Array(collapsedAccountIds), forKey: Self.collapsedAccountsDefaultsKey)
            pruneHiddenPopoverSelection()
        }
    }

    public var collapsedRepoKeys: Set<String> = Set(
        UserDefaults.standard.stringArray(forKey: AppStore.collapsedReposDefaultsKey) ?? []
    ) {
        didSet {
            UserDefaults.standard.set(Array(collapsedRepoKeys), forKey: Self.collapsedReposDefaultsKey)
            pruneHiddenPopoverSelection()
        }
    }

    // Feedback & ephemeral UI state
    public var transientToast: TransientToastState?
    public var transientStatusMessage: String? {
        get { transientToast?.message }
        set {
            if let value = newValue {
                transientToast = TransientToastState(message: value, undoActionId: nil)
            } else {
                transientToast = nil
            }
        }
    }
    public var lastErrorMessage: String?
    public var dismissedSsoBanner: Bool = false
    public var globalShortcutConflict: Bool = false
    public var loginItemStatus: LoginItemController.Status = .unavailable
    public var osNotificationStatus: OSNotificationAuthorizationStatus = .unbundled
    public var pendingOpenMainWindow: Bool = false
    public var presentingHelpSheet: Bool = false

    // Add Account identifiable modal sheet, host-scoped confirmations & OAuth Device Flow state
    public var addAccountSheetRequest: AddAccountSheetRequest?
    public var pendingRemoteDelete: PendingRemoteDelete?
    public var pendingConfirmation: PendingConfirmation?
    public var activeDeviceFlow: FfiDeviceFlowSession?
    public var deviceFlowPolling: Bool = false
    public var deviceFlowErrorMessage: String?

    // Compatibility read-only properties for tests & sheets
    public var presentingAddAccountForge: String? { addAccountSheetRequest?.forge }
    public var presentingAddAccountHostname: String? { addAccountSheetRequest?.hostname }
    public var addAccountSheetHost: AddAccountSheetHost? { addAccountSheetRequest?.host }

    // SwiftUI Scene action hooks (registered by ForgeCueApp scenes)
    public var onToggleMenuBarPopover: (() -> Void)?
    public var onOpenMainWindow: (() -> Void)?
    public var onOpenSettings: ((SettingsPane?) -> Void)?
    public var onDismissMenuBarPopover: (() -> Void)?
    public var onBeforePresentUpdaterUI: (() -> Void)?
    public var isViewingInboxWindow: (() -> Bool)?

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
    var mainSearchDebounceTask: Task<Void, Never>?
    var popoverSearchDebounceTask: Task<Void, Never>?
    var relativeClockTask: Task<Void, Never>?
    var pendingCommits: [UUID: PendingUndoableCommit] = [:]
    var lastSelectedByDestination: [SidebarDestination: String] = [:]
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
        self.validateRestoredSidebarDestination()
        self.requeryAllSurfaces()
    }

    // MARK: - Derived Read-Only Properties

    public var effectiveLanguage: AppLanguage {
        AppLanguage.resolveEffective(preference: config.ui.language)
    }

    public var hasActiveMainSearch: Bool {
        !mainSearchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    public var hasActivePopoverSearch: Bool {
        !popoverSearchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    /// True when portable/local filter rules OR category/search filters narrow the main inbox.
    public var hasActiveFilters: Bool {
        config.filters.hasActivePortableFilters
            || !localAccountFilters.isEmpty
            || activeCategory != .all
            || hasActiveMainSearch
    }

    public var hasActivePopoverFilters: Bool {
        config.filters.hasActivePortableFilters
            || !localAccountFilters.isEmpty
            || popoverScope != .all
            || hasActivePopoverSearch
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

    /// All currently selected notifications in the Main Window list in visible display order.
    public var selectedNotifications: [FfiNotification] {
        guard !selectedNotificationKeys.isEmpty else { return [] }
        return visibleNotifications.filter { selectedNotificationKeys.contains($0.compositeKey) }
    }

    /// Single selected notification for Column 3 detail reader (`nil` when 0 or >1 items selected).
    public var selectedNotification: FfiNotification? {
        guard selectedNotificationKeys.count == 1, let key = selectedNotificationKeys.first else {
            return nil
        }
        return visibleNotifications.first(where: { $0.compositeKey == key })
    }

    public var selectedPopoverNotification: FfiNotification? {
        guard let key = popoverSelectedKey else { return nil }
        return visiblePopoverItems.first(where: { $0.compositeKey == key })
    }

    /// Currently visible (uncollapsed) items in the Menu Bar Popover in exact visual order so
    /// keyboard `↑`/`↓` navigation never targets notifications hidden inside collapsed sections.
    public var visiblePopoverItems: [FfiNotification] {
        let groupBy = config.ui.groupBy
        if groupBy == "DATE" {
            return popoverItems
        }
        if ["ACCOUNT", "SOURCE_CATEGORY", "URGENCY"].contains(groupBy) {
            if popoverGroups.isEmpty {
                return popoverItems
            }
            return popoverGroups
                .filter { !collapsedRepoKeys.contains($0.id) }
                .flatMap(\.notifications)
        }
        if popoverAccountSections.isEmpty {
            return popoverItems
        }
        var out: [FfiNotification] = []
        let showAccountHeader = snapshot.accounts.count > 1 || config.ui.showAccountHeader
        for acctSection in popoverAccountSections {
            if showAccountHeader && collapsedAccountIds.contains(acctSection.account.id) {
                continue
            }
            if !acctSection.repoSections.isEmpty {
                for repoSection in acctSection.repoSections {
                    let redundantHeader = showAccountHeader && (
                        repoSection.repoFullName == acctSection.account.login
                            || PresentationMapping.displayContainerName(repoSection.repoFullName)
                            == PresentationMapping.displayAccountHandle(acctSection.account)
                    )
                    if !redundantHeader && collapsedRepoKeys.contains(repoSection.id) {
                        continue
                    }
                    out.append(contentsOf: repoSection.notifications)
                }
            } else {
                out.append(contentsOf: acctSection.notifications)
            }
        }
        return out
    }

    /// Active single notification target used by tests and fallback command wiring.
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

    public func presentHelpSheet() {
        onOpenMainWindow?()
        presentingHelpSheet = true
    }

    public func presentAddAccountSheet(
        forge: String = "github",
        hostname: String? = nil,
        host: AddAccountSheetHost
    ) {
        deferredSheetTask?.cancel()
        deferredSheetTask = nil

        // Never stack a second modal sheet over an already open sheet (`sheets.md › Best practices`).
        if let existing = addAccountSheetRequest, existing.host == host {
            addAccountSheetRequest = AddAccountSheetRequest(forge: forge, hostname: hostname, host: host)
            return
        }

        if host == .settings {
            openSettings(pane: .accounts)
            if onOpenSettings != nil {
                // Wait for the Settings NSWindow before attaching `.sheet(item:)` and abort cleanly
                // if it does not materialize instead of leaving stale sheet state behind.
                deferredSheetTask = Task { @MainActor [weak self] in
                    var windowReady = true
                    if let app = NSApp, !app.windows.isEmpty {
                        windowReady = false
                        for _ in 0..<24 {
                            if let win = app.windows.first(where: { win in
                                guard win.isVisible else { return false }
                                let id = (win.identifier?.rawValue ?? "").lowercased()
                                let cls = NSStringFromClass(type(of: win))
                                return id.contains("settings") || id.contains("preferences")
                                    || cls.contains("Settings") || cls.contains("Preferences")
                            }) {
                                // Do not stack if Settings already presents a sheet/panel
                                if win.attachedSheet != nil {
                                    self?.deferredSheetTask = nil
                                    return
                                }
                                windowReady = true
                                break
                            }
                            try? await Task.sleep(for: .milliseconds(25))
                            if Task.isCancelled { return }
                        }
                        if windowReady {
                            try? await Task.sleep(for: .milliseconds(30))
                        }
                    } else {
                        try? await Task.sleep(for: .milliseconds(50))
                    }
                    guard !Task.isCancelled, let self, windowReady else {
                        self?.deferredSheetTask = nil
                        return
                    }
                    self.deferredSheetTask = nil
                    self.addAccountSheetRequest = AddAccountSheetRequest(
                        forge: forge,
                        hostname: hostname,
                        host: host
                    )
                }
                return
            }
        }
        addAccountSheetRequest = AddAccountSheetRequest(
            forge: forge,
            hostname: hostname,
            host: host
        )
    }

    public func dismissAddAccountSheet() {
        deferredSheetTask?.cancel()
        deferredSheetTask = nil
        cancelDeviceFlow()
        addAccountSheetRequest = nil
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
            },
            shouldSuppressForegroundBanners: { [weak self] in
                guard let self else { return false }
                return self.isMenuBarPopoverActive || (self.isViewingInboxWindow?() == true)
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

    /// Prompts macOS for notification authorization in context and updates `osNotificationStatus`.
    public func requestNotificationPermission() async {
        let status = await notificationsDelivery.requestAuthorization()
        osNotificationStatus = status
        if status == .authorized {
            lastErrorMessage = nil
            notificationsDelivery.syncBadgeCount(Int(snapshot.badgeCount))
        }
    }

    /// Requests notification permission ONLY in context (e.g., right after enrolling the first account
    /// or enabling banners in Settings), never on cold launch (`privacy.md › Requesting permission`).
    public func requestNotificationPermissionInContextIfNeeded() async {
        guard config.platform.showNotifications else { return }
        let current = await notificationsDelivery.currentAuthorizationStatus()
        osNotificationStatus = current
        if current == .notDetermined {
            await requestNotificationPermission()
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
        // Never prompt for notification authorization on cold launch; query status only.
        self.osNotificationStatus = await notificationsDelivery.configure(
            language: effectiveLanguage,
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
            },
            shouldSuppressForegroundBanners: { [weak self] in
                guard let self else { return false }
                return self.isMenuBarPopoverActive || (self.isViewingInboxWindow?() == true)
            }
        )

        let eng = self.engine
        lifecycleBridge.start(
            onSleep: { eng.notifySystemSleep() },
            onWake: { eng.notifySystemWake() },
            onNetworkChange: { online in eng.notifyNetworkChange(online: online) }
        )

        syncGlobalShortcutIfChanged()
        updater.start(
            initialAutomaticUpdatesPolicy: config.platform.automaticUpdates,
            onBeforePresentUI: { [weak self] in
                self?.onBeforePresentUpdaterUI?()
            },
            shouldShowUpdateNotifications: { [weak self] in
                self?.config.platform.showUpdateNotifications ?? true
            }
        )
        startRelativeClock()
        refreshSnapshotFromCore()
    }

    public func shutdown() async {
        // Flush any pending delayed-commit Undo actions before shutting down Core so quitting
        // within the 4.5s undo window never silently drops user actions.
        await flushPendingUndoCommits()

        cancelDeviceFlow()
        transientStatusTask?.cancel()
        transientStatusTask = nil
        systemStatusRefreshTask?.cancel()
        systemStatusRefreshTask = nil
        deferredSheetTask?.cancel()
        deferredSheetTask = nil
        mainSearchDebounceTask?.cancel()
        mainSearchDebounceTask = nil
        popoverSearchDebounceTask?.cancel()
        popoverSearchDebounceTask = nil
        relativeClockTask?.cancel()
        relativeClockTask = nil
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
        relativeClockDate = Date()
        refreshSystemIntegrationStatuses()
        Task {
            _ = try? await engine.notifyWindowFocused()
        }
    }

    private func startRelativeClock() {
        relativeClockTask?.cancel()
        relativeClockTask = Task { @MainActor [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(60))
                guard !Task.isCancelled, let self else { break }
                self.relativeClockDate = Date()
            }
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
        let wasEmpty = visibleNotifications.isEmpty
        self.snapshot = engine.snapshot()
        self.facetCounts = FacetCountsModel(ffi: engine.facetCounts())
        self.localAccountFilters = pendingLocalAccountFilters ?? engine.localAccountFilters()
        self.rebuildSnapshotIndexes()
        self.validateRestoredSidebarDestination()
        self.requeryAllSurfaces()
        self.notificationsDelivery.syncBadgeCount(Int(snapshot.badgeCount))

        // On cold launch initial sync population, select the first item without stealing focus
        if wasEmpty && selectedNotificationKeys.isEmpty && !visibleNotifications.isEmpty {
            restoreOrSelectInitialMainItem()
        }
    }

    private func validateRestoredSidebarDestination() {
        switch sidebarSelection {
        case .account(let aid) where !snapshot.accounts.isEmpty && accountsById[aid] == nil:
            suppressRequery = true
            sidebarSelection = .inbox
            suppressRequery = false
        case .container(let aid, _) where !snapshot.accounts.isEmpty && accountsById[aid] == nil:
            suppressRequery = true
            sidebarSelection = .inbox
            suppressRequery = false
        default:
            break
        }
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

    private func scheduleDebouncedMainSearch() {
        mainSearchDebounceTask?.cancel()
        if mainSearchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            requeryVisibleNotifications(preserveAdjacentSelection: false)
            return
        }
        mainSearchDebounceTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(110))
            guard !Task.isCancelled, let self else { return }
            self.requeryVisibleNotifications(preserveAdjacentSelection: false)
            let count = self.visibleNotifications.count
            self.postAccessibilityAnnouncement(
                L10n.plural("inbox.subtitle_filtered", count: count, language: self.effectiveLanguage)
            )
        }
    }

    private func scheduleDebouncedPopoverSearch() {
        popoverSearchDebounceTask?.cancel()
        if popoverSearchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            requeryPopoverNotifications(preserveAdjacentSelection: false)
            return
        }
        popoverSearchDebounceTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(110))
            guard !Task.isCancelled, let self else { return }
            self.requeryPopoverNotifications(preserveAdjacentSelection: false)
            let count = self.visiblePopoverItems.count
            self.postAccessibilityAnnouncement(
                L10n.plural("inbox.subtitle_filtered", count: count, language: self.effectiveLanguage)
            )
        }
    }

    /// Query visible notifications via Rust Core (`FfiEngine.queryNotifications` / `queryGroups`),
    /// delegating ALL sidebar destination and Apple Mail category predicates to Rust Core.
    public func requeryVisibleNotifications(preserveAdjacentSelection: Bool = true) {
        let previousItems = self.visibleNotifications
        let previousSingleIndex: Int? = {
            guard selectedNotificationKeys.count == 1, let key = selectedNotificationKeys.first else {
                return nil
            }
            return previousItems.firstIndex(where: { $0.compositeKey == key })
        }()

        let trimmed = mainSearchText.trimmingCharacters(in: .whitespacesAndNewlines)
        let broadenToAll = !trimmed.isEmpty && mainSearchScope == .allNotifications

        var queryAccountIds = localAccountFilters
        var unreadOnly: Bool? = (!broadenToAll && activeCategory == .unread) ? true : nil
        var repository: String? = nil
        var categorySlug: String? = (!broadenToAll && activeCategory != .all && activeCategory != .unread)
            ? activeCategory.rawValue
            : nil

        if !broadenToAll {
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

        let hidden = pendingOptimisticHiddenKeys
        let decorate = screenshotDemoNotificationDecorator
        if config.ui.groupBy == "DATE" {
            let rawResults = ((try? engine.queryNotifications(params: params)) ?? [])
                .filter { !hidden.contains($0.compositeKey) }
            self.visibleNotifications = decorate.map { fn in rawResults.map(fn) } ?? rawResults
            self.groupedVisibleSections = []
        } else {
            let coreGroups = (try? engine.queryGroups(params: params)) ?? []
            let sections = coreGroups.compactMap { group -> RepoNotificationSection? in
                let filtered = group.notifications.filter { !hidden.contains($0.compositeKey) }
                guard !filtered.isEmpty else { return nil }
                var mutated = group
                mutated.notifications = decorate.map { fn in filtered.map(fn) } ?? filtered
                mutated.unreadCount = UInt64(mutated.notifications.filter(\.unread).count)
                return RepoNotificationSection(group: mutated)
            }
            self.groupedVisibleSections = sections
            self.visibleNotifications = sections.flatMap(\.notifications)
        }
        let results = self.visibleNotifications
        let validKeys = Set(results.map(\.compositeKey))

        if !selectedNotificationKeys.isEmpty {
            let surviving = selectedNotificationKeys.intersection(validKeys)
            if !surviving.isEmpty {
                if surviving != selectedNotificationKeys {
                    selectedNotificationKeys = surviving
                }
            } else if preserveAdjacentSelection, let oldIdx = previousSingleIndex, !results.isEmpty {
                selectedNotificationKeys = [results[min(oldIdx, results.count - 1)].compositeKey]
            } else {
                selectedNotificationKeys = []
            }
        } else if previousItems.isEmpty, !results.isEmpty {
            restoreOrSelectInitialMainItem()
        }
    }

    func restoreOrSelectInitialMainItem() {
        guard !visibleNotifications.isEmpty else {
            selectedNotificationKeys = []
            return
        }
        if let cached = lastSelectedByDestination[sidebarSelection],
           visibleNotifications.contains(where: { $0.compositeKey == cached })
        {
            selectedNotificationKeys = [cached]
        } else if let first = visibleNotifications.first {
            selectedNotificationKeys = [first.compositeKey]
        }
    }

    /// Re-query and cache notifications for the Menu Bar Window so SwiftUI `body` never invokes FFI.
    /// Supports all 5 Rust Core grouping modes (`REPOSITORY`, `DATE`, `ACCOUNT`, `SOURCE_CATEGORY`, `URGENCY`).
    public func requeryPopoverNotifications(preserveAdjacentSelection: Bool = true) {
        let previousItems = self.visiblePopoverItems
        let previousSelectedIndex = popoverSelectedKey.flatMap { key in
            previousItems.firstIndex(where: { $0.compositeKey == key })
        }

        let trimmed = popoverSearchText.trimmingCharacters(in: .whitespacesAndNewlines)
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

        let hidden = pendingOptimisticHiddenKeys
        let decorate = screenshotDemoNotificationDecorator
        let mappedGroups: [RepoNotificationSection]
        let results: [FfiNotification]
        if groupBy == "DATE" {
            mappedGroups = []
            let rawResults = ((try? engine.queryNotifications(params: params)) ?? [])
                .filter { !hidden.contains($0.compositeKey) }
            results = decorate.map { fn in rawResults.map(fn) } ?? rawResults
        } else {
            let coreGroups = (try? engine.queryGroups(params: params)) ?? []
            mappedGroups = coreGroups.compactMap { group -> RepoNotificationSection? in
                let filtered = group.notifications.filter { !hidden.contains($0.compositeKey) }
                guard !filtered.isEmpty else { return nil }
                var mutated = group
                mutated.notifications = decorate.map { fn in filtered.map(fn) } ?? filtered
                mutated.unreadCount = UInt64(mutated.notifications.filter(\.unread).count)
                return RepoNotificationSection(group: mutated)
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

        let visibleNow = self.visiblePopoverItems
        if let exp = expandedPopoverNotificationKey,
           !visibleNow.contains(where: { $0.compositeKey == exp })
        {
            expandedPopoverNotificationKey = nil
        }
        if let sel = popoverSelectedKey,
           !visibleNow.contains(where: { $0.compositeKey == sel })
        {
            if preserveAdjacentSelection, let oldIdx = previousSelectedIndex, !visibleNow.isEmpty {
                popoverSelectedKey = visibleNow[min(oldIdx, visibleNow.count - 1)].compositeKey
            } else {
                popoverSelectedKey = nil
            }
        }
    }

    private func pruneHiddenPopoverSelection() {
        let visibleKeys = Set(visiblePopoverItems.map(\.compositeKey))
        if let sel = popoverSelectedKey, !visibleKeys.contains(sel) {
            popoverSelectedKey = nil
        }
        if let exp = expandedPopoverNotificationKey, !visibleKeys.contains(exp) {
            expandedPopoverNotificationKey = nil
        }
    }

    // MARK: - Transient Feedback, Delayed-Commit Undo & VoiceOver Announcements

    public func postAccessibilityAnnouncement(_ message: String) {
        let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        AccessibilityNotification.Announcement(trimmed).post()
    }

    public func showTransientStatus(_ message: String, undoActionId: UUID? = nil, durationSeconds: Double = 3.0) {
        transientStatusTask?.cancel()
        let toast = TransientToastState(message: message, undoActionId: undoActionId)
        transientToast = toast
        postAccessibilityAnnouncement(message)
        transientStatusTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(durationSeconds))
            guard !Task.isCancelled, let self, self.transientToast?.id == toast.id else { return }
            self.transientToast = nil
        }
    }

    public func dismissTransientStatus() {
        transientStatusTask?.cancel()
        transientStatusTask = nil
        transientToast = nil
    }

    /// Schedules an irreversible remote triage mutation behind a 4.5-second Undo window while
    /// optimistically hiding the target rows immediately, registering `UndoManager` (`⌘Z`) and
    /// surfacing an inline Undo button (`undo-and-redo.md`).
    func enqueueUndoableMutation(
        actionName: String,
        toastMessage: String,
        hiddenKeys: Set<String>,
        undoManager: UndoManager?,
        delaySeconds: Double = 4.5,
        perform: @escaping @MainActor () async -> Void
    ) {
        let commitId = UUID()
        pendingOptimisticHiddenKeys.formUnion(hiddenKeys)
        requeryAllSurfaces()

        let executeNow: @MainActor () async -> Void = { [weak self] in
            guard let self else { return }
            guard let entry = self.pendingCommits.removeValue(forKey: commitId) else { return }
            entry.task.cancel()
            await perform()
            self.pendingOptimisticHiddenKeys.subtract(entry.hiddenKeys)
            self.refreshSnapshotFromCore()
        }

        let task = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(delaySeconds))
            guard !Task.isCancelled, self != nil else { return }
            await executeNow()
        }

        pendingCommits[commitId] = PendingUndoableCommit(
            id: commitId,
            actionName: actionName,
            hiddenKeys: hiddenKeys,
            task: task,
            executeNow: executeNow
        )

        undoManager?.registerUndo(withTarget: self) { target in
            MainActor.assumeIsolated {
                target.undoPendingCommit(id: commitId)
            }
        }
        undoManager?.setActionName(actionName)

        showTransientStatus(toastMessage, undoActionId: commitId, durationSeconds: delaySeconds + 0.25)
    }

    public func undoPendingCommit(id: UUID) {
        guard let entry = pendingCommits.removeValue(forKey: id) else { return }
        entry.task.cancel()
        pendingOptimisticHiddenKeys.subtract(entry.hiddenKeys)
        requeryAllSurfaces()
        restoreSelectionAfterUndo(restoredHiddenKeys: entry.hiddenKeys)
        showTransientStatus(
            L10n.f("status.undone", language: effectiveLanguage, entry.actionName),
            undoActionId: nil,
            durationSeconds: 2.5
        )
    }

    func restoreSelectionAfterUndo(restoredHiddenKeys: Set<String>) {
        let restoredMainKeys = Set(
            visibleNotifications
                .map(\.compositeKey)
                .filter { restoredHiddenKeys.contains($0) }
        )
        if !restoredMainKeys.isEmpty {
            selectedNotificationKeys = restoredMainKeys
        }
        if let firstRestoredPopover = visiblePopoverItems.first(where: {
            restoredHiddenKeys.contains($0.compositeKey)
        }) {
            popoverSelectedKey = firstRestoredPopover.compositeKey
        }
    }

    public func flushPendingUndoCommits() async {
        let entries = Array(pendingCommits.values)
        for entry in entries {
            await entry.executeNow()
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
