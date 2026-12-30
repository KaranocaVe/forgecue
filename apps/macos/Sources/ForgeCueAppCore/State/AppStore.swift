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
    static let sidebarDefaultsKey = "forgecue.nav.sidebarSelection"
    static let popoverScopeDefaultsKey = "forgecue.nav.popoverScope"
    static let collapsedAccountsDefaultsKey = "forgecue.nav.collapsedAccountIds"
    static let collapsedReposDefaultsKey = "forgecue.nav.collapsedRepoKeys"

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

    /// Most recent Core-level global error delivered via `FfiStateEvent.statusChanged(..., globalError:)`
    /// or snapshot refresh.
    public internal(set) var activeGlobalError: FfiErrorInfo?

    // Pre-indexed O(1) lookup caches (rebuilt only on snapshot refresh)
    public internal(set) var accountsById: [String: FfiAccount] = [:]
    public internal(set) var bucketsByAccountId: [String: FfiAccountNotifications] = [:]
    public internal(set) var actionFailuresByKey: [String: FfiActionFailure] = [:]
    public internal(set) var perAccountUnreadById: [String: Int] = [:]

    // Optimistic in-flight & delayed-commit undo state
    public internal(set) var inFlightNotificationKeys: Set<String> = []
    public internal(set) var inFlightRepoKeys: Set<String> = []
    public internal(set) var isMarkingAllRead: Bool = false
    public var pendingOptimisticHiddenKeys: Set<String> {
        undoCoordinator.pendingOptimisticHiddenKeys
    }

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
                if isPopoverOpen {
                    popoverNeedsRequery = false
                    requeryPopoverNotifications(preserveAdjacentSelection: false)
                } else {
                    popoverNeedsRequery = true
                }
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

    /// Tracks whether the Menu Bar popover window is currently open/visible so background refreshes
    /// skip redundant popover queries while closed and refresh immediately upon opening.
    public var isPopoverOpen: Bool = false {
        didSet {
            if isPopoverOpen && !oldValue && popoverNeedsRequery {
                popoverNeedsRequery = false
                requeryPopoverNotifications()
            }
        }
    }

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

    // Feedback & ephemeral UI state (reactive facade over UndoCoordinator)
    public var transientToast: TransientToastState? {
        get { undoCoordinator.transientToast }
        set { undoCoordinator.setTransientToast(newValue) }
    }
    public var transientStatusMessage: String? {
        get { undoCoordinator.transientToast?.message }
        set {
            if let value = newValue {
                undoCoordinator.setTransientToast(TransientToastState(message: value, undoActionId: nil))
            } else {
                undoCoordinator.setTransientToast(nil)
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

    // Add Account identifiable modal sheet, host-scoped confirmations & OAuth Device Flow facade
    public var addAccountSheetRequest: AddAccountSheetRequest?
    public var pendingRemoteDelete: PendingRemoteDelete? {
        didSet {
            if pendingRemoteDelete == nil {
                pendingDeferredSafeDone = nil
            }
        }
    }
    public var pendingConfirmation: PendingConfirmation?
    public var activeDeviceFlow: FfiDeviceFlowSession? { deviceFlow.activeSession }
    public var deviceFlowPolling: Bool { deviceFlow.isPolling }
    public var deviceFlowErrorMessage: String? {
        get { deviceFlow.errorMessage }
        set { deviceFlow.errorMessage = newValue }
    }

    // Compatibility read-only properties for tests & sheets
    public var presentingAddAccountForge: String? { addAccountSheetRequest?.forge }
    public var presentingAddAccountHostname: String? { addAccountSheetRequest?.hostname }
    public var addAccountSheetHost: AddAccountSheetHost? { addAccountSheetRequest?.host }

    // SwiftUI Scene action hooks (registered by ForgeCueApp scenes)
    public var onToggleMenuBarPopover: (() -> Void)?
    public var onOpenMainWindow: (() -> Void)?
    public var onOpenSettings: ((SettingsPane?) -> Void)?
    public var onDismissMenuBarPopover: (() -> Void)?
    public var onSwiftUIDismissMenuBarPopover: (() -> Void)?
    public var onBeforePresentUpdaterUI: (() -> Void)?
    public var isViewingInboxWindow: (() -> Bool)?

    // Composed coordinators & platform collaborators
    public let undoCoordinator: UndoCoordinator
    public let deviceFlow: DeviceFlowCoordinator
    public let windowRegistry: WindowRegistry
    public let updater = SparkleUpdaterController()

    #if DEBUG || FORGECUE_DEMO_HARNESS
    /// Strictly opt-in display-only transform used exclusively by offline screenshot capture harnesses
    /// (compiled out completely in production Release builds).
    public var screenshotDemoNotificationDecorator: ((FfiNotification) -> FfiNotification)?
    #endif

    // Internal collaborators accessed by AppStore extensions
    let engine: FfiEngine
    let notificationsDelivery = NativeNotificationDelivery()
    let lifecycleBridge = SystemLifecycleBridge()
    let hotKeyManager = GlobalHotKeyManager()
    var subscription: FfiSubscription?
    var observerStreamTask: Task<Void, Never>?
    var observerContinuation: AsyncStream<CoreObserverMessage>.Continuation?
    var systemStatusRefreshTask: Task<Void, Never>?
    var deferredSheetTask: Task<Void, Never>?
    var mainSearchDebounceTask: Task<Void, Never>?
    var popoverSearchDebounceTask: Task<Void, Never>?
    var relativeClockTask: Task<Void, Never>?
    var lastConfigMutationTask: Task<Void, Never>?
    var configMutationGeneration: UInt64 = 0
    var pendingDeferredSafeDone: (items: [FfiNotification], undoManager: UndoManager?)?
    var lastSelectedByDestination: [SidebarDestination: String] = [:]
    var localAccountFilterGeneration: UInt64 = 0
    var pendingLocalAccountFilters: [String]?
    var lastShortcutConfig: (enabled: Bool, accelerator: String)?
    var suppressRequery: Bool = false
    var popoverNeedsRequery: Bool = true
    var popoverQueryCount: Int = 0
    var lastErrorWasFromGlobalStatus: Bool = false
    private var startTask: Task<Void, Never>?

    public init(engine: FfiEngine, windowRegistry: WindowRegistry = .shared) {
        self.engine = engine
        self.windowRegistry = windowRegistry
        self.undoCoordinator = UndoCoordinator()
        self.deviceFlow = DeviceFlowCoordinator(engine: engine)
        let initialSnapshot = engine.snapshot()
        self.snapshot = initialSnapshot
        self.activeGlobalError = initialSnapshot.globalError
        self.providers = engine.listProviders()
        let initialConfig = AppConfigModel.decode(from: (try? engine.getConfigJson()) ?? "{}")
        self.config = initialConfig
        let initialUnreadOnly: Bool? = (!initialConfig.settings.fetchReadNotifications && !initialConfig.settings.delayNotificationState)
            ? true
            : nil
        self.facetCounts = FacetCountsModel(ffi: engine.facetCountsFiltered(unreadOnly: initialUnreadOnly))
        self.localAccountFilters = engine.localAccountFilters()
        self.loginItemStatus = LoginItemController.currentStatus()
        self.wireCoordinators()
        self.rebuildSnapshotIndexes()
        self.validateRestoredSidebarDestination()
        self.requeryAllSurfaces()
    }

    private func wireCoordinators() {
        undoCoordinator.configure(
            languageProvider: { [weak self] in self?.effectiveLanguage ?? .english },
            onOptimisticKeysChanged: { [weak self] in self?.requeryAllSurfaces() },
            onCommitCompleted: { [weak self] in self?.refreshSnapshotFromCore() },
            onUndoRestored: { [weak self] keys in self?.restoreSelectionAfterUndo(restoredHiddenKeys: keys) },
            onAccessibilityAnnouncement: { [weak self] msg in self?.postAccessibilityAnnouncement(msg) }
        )
        deviceFlow.configure(
            languageProvider: { [weak self] in self?.effectiveLanguage ?? .english },
            openExternalUrl: { [weak self] url, forceForeground in
                self?.openExternalUrl(url, forceForeground: forceForeground)
            },
            showTransientStatus: { [weak self] message in
                self?.showTransientStatus(message)
            },
            onAuthorized: { [weak self] wasFirstAccount in
                guard let self else { return }
                self.lastErrorMessage = nil
                self.addAccountSheetRequest = nil
                await self.refreshNow(force: true)
                if wasFirstAccount {
                    await self.requestNotificationPermissionInContextIfNeeded()
                }
            }
        )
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
            || config.settings.participating
            || !localAccountFilters.isEmpty
            || activeCategory != .all
            || hasActiveMainSearch
    }

    public var hasActivePopoverFilters: Bool {
        config.filters.hasActivePortableFilters
            || config.settings.participating
            || !localAccountFilters.isEmpty
            || popoverScope != .all
            || hasActivePopoverSearch
    }

    public var activeFilterCount: Int {
        config.filters.activeCount
            + (config.settings.participating ? 1 : 0)
            + localAccountFilters.count
    }

    public var reviewRequestsCount: Int { facetCounts.categories["reviews"] ?? 0 }
    public var mentionsCount: Int { facetCounts.categories["mentions"] ?? 0 }
    public var alertsCount: Int { facetCounts.categories["alerts"] ?? 0 }
    public var tasksCount: Int { facetCounts.categories["tasks"] ?? 0 }
    public var feedsCount: Int { facetCounts.categories["feeds"] ?? 0 }
    public var assignedCount: Int { facetCounts.reasons["assign"] ?? 0 }

    public func provider(for id: String) -> FfiProviderDescriptor? {
        providers.first(where: { $0.id == id })
    }

    public func accountWebUrls(for accountId: String) -> FfiAccountWebUrls? {
        try? engine.accountWebUrls(accountId: accountId)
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

    /// Active single notification target used by tests and fallback command wiring.
    public var activeActionNotification: FfiNotification? {
        isMenuBarPopoverActive ? selectedPopoverNotification : selectedNotification
    }

    public func account(for id: String) -> FfiAccount? { accountsById[id] }
    public func bucket(for accountId: String) -> FfiAccountNotifications? { bucketsByAccountId[accountId] }
    public func actionFailure(for compositeKey: String) -> FfiActionFailure? { actionFailuresByKey[compositeKey] }

    /// Cached popover notification list (zero FFI call inside SwiftUI `body`).
    public func popoverNotifications() -> [FfiNotification] { popoverItems }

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
        if let pane { selectedSettingsPane = pane }
        onOpenSettings?(pane)
    }

    public func presentHelpSheet() {
        guard addAccountSheetRequest == nil else { return }
        onOpenMainWindow?()
        presentingHelpSheet = true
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
            self.activeGlobalError = self.snapshot.globalError
            try await engine.start()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }

        self.loginItemStatus = LoginItemController.currentStatus()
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
        // Flush pending delayed-commit Undo actions and serialized config writes before stopping Core.
        await undoCoordinator.shutdown()
        await flushPendingConfigMutations()

        deviceFlow.cancel()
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

    func handleCoreEvent(_ event: FfiStateEvent) {
        switch event {
        case .statusChanged(let revision, let status, let isOnline, let isPaused, let globalError):
            refreshSnapshotFromCore()
            if revision >= snapshot.revision {
                snapshot.status = status
                snapshot.isOnline = isOnline
                snapshot.isPaused = isPaused
                snapshot.globalError = globalError
                activeGlobalError = globalError
            } else {
                activeGlobalError = snapshot.globalError
            }
            if let effectiveError = activeGlobalError {
                let msg = L10n.errorDescription(effectiveError.kind, language: effectiveLanguage)
                if !visibleNotifications.isEmpty || !popoverItems.isEmpty {
                    lastErrorMessage = msg
                    lastErrorWasFromGlobalStatus = true
                }
                postAccessibilityAnnouncement(msg)
            } else if snapshot.status == "success" && lastErrorWasFromGlobalStatus {
                lastErrorMessage = nil
                lastErrorWasFromGlobalStatus = false
            }
        case .newNotificationsArrived(_, let arriving):
            // Refresh snapshot & account index BEFORE delivering banners so newly added accounts resolve cleanly.
            refreshSnapshotFromCore()
            notificationsDelivery.deliverNewNotifications(
                arriving,
                language: effectiveLanguage,
                showSystemAlert: config.platform.showNotifications,
                playSound: config.platform.playSound,
                hasRemainingUnread: snapshot.unreadCount > 0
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
