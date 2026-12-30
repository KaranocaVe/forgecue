import ForgeCueFFI
import Foundation

// MARK: - Lossless Configuration Patching, Filters, Shortcuts, Undo & Resets

public extension AppStore {
    /// Awaits completion of all in-flight FIFO configuration mutations (`patchConfigJson`, resets, reloads).
    func flushPendingConfigMutations() async {
        while let pending = lastConfigMutationTask {
            await pending.value
            if lastConfigMutationTask == pending {
                break
            }
        }
    }

    /// Applies an optimistic configuration change and persists ONLY the minimal RFC 7396 JSON Merge
    /// Patch via `engine.patchConfigJson(patchJson:)` so unknown forward-compatible keys in `config.json`
    /// are never overwritten or dropped.
    func updateConfig(
        undoManager: UndoManager? = nil,
        actionName: String? = nil,
        _ mutate: (inout AppConfigModel) -> Void
    ) {
        let previousConfig = self.config
        let previousAutomaticUpdates = self.config.platform.automaticUpdates
        let previousShowNotifications = self.config.platform.showNotifications
        var next = self.config
        mutate(&next)
        guard let patchJson = AppConfigModel.mergePatchJson(from: previousConfig, to: next) else { return }

        configMutationGeneration &+= 1
        let generation = configMutationGeneration

        // Apply optimistic state immediately on @MainActor so SwiftUI bindings never snap back.
        self.config = next
        applyLocalConfigSideEffects(
            previousAutomaticUpdates: previousAutomaticUpdates,
            previousShowNotifications: previousShowNotifications
        )

        if let undoManager {
            undoManager.registerUndo(withTarget: self) { target in
                MainActor.assumeIsolated {
                    target.restoreConfigSnapshot(previousConfig, undoManager: undoManager, actionName: actionName)
                }
            }
            if let actionName {
                undoManager.setActionName(actionName)
            }
        }

        enqueueConfigMutation { [weak self] in
            guard let self else { return }
            do {
                let saved = try await self.engine.patchConfigJson(patchJson: patchJson)
                if generation == self.configMutationGeneration {
                    self.config = AppConfigModel.decode(from: saved)
                    self.applyLocalConfigSideEffects(
                        previousAutomaticUpdates: previousAutomaticUpdates,
                        previousShowNotifications: previousShowNotifications
                    )
                    self.lastErrorMessage = nil
                    self.refreshSnapshotFromCore()
                }
            } catch {
                if generation == self.configMutationGeneration {
                    if let currentRaw = try? self.engine.getConfigJson() {
                        self.config = AppConfigModel.decode(from: currentRaw)
                    } else {
                        self.config = previousConfig
                    }
                    self.updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
                    self.notificationsDelivery.refreshCategories(language: self.effectiveLanguage)
                    self.syncGlobalShortcutIfChanged()
                    self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
                    self.refreshSnapshotFromCore()
                }
            }
        }
    }

    private func restoreConfigSnapshot(
        _ snapshotConfig: AppConfigModel,
        undoManager: UndoManager?,
        actionName: String?
    ) {
        let current = self.config
        guard let patchJson = AppConfigModel.mergePatchJson(from: current, to: snapshotConfig) else { return }

        let previousAutomaticUpdates = current.platform.automaticUpdates
        let previousShowNotifications = current.platform.showNotifications
        configMutationGeneration &+= 1
        let generation = configMutationGeneration

        self.config = snapshotConfig
        applyLocalConfigSideEffects(
            previousAutomaticUpdates: previousAutomaticUpdates,
            previousShowNotifications: previousShowNotifications
        )

        if let undoManager {
            undoManager.registerUndo(withTarget: self) { target in
                MainActor.assumeIsolated {
                    target.restoreConfigSnapshot(current, undoManager: undoManager, actionName: actionName)
                }
            }
            if let actionName {
                undoManager.setActionName(actionName)
            }
        }

        enqueueConfigMutation { [weak self] in
            guard let self else { return }
            do {
                let saved = try await self.engine.patchConfigJson(patchJson: patchJson)
                if generation == self.configMutationGeneration {
                    self.config = AppConfigModel.decode(from: saved)
                    self.applyLocalConfigSideEffects(
                        previousAutomaticUpdates: previousAutomaticUpdates,
                        previousShowNotifications: previousShowNotifications
                    )
                    self.lastErrorMessage = nil
                    self.refreshSnapshotFromCore()
                }
            } catch {
                if generation == self.configMutationGeneration {
                    if let currentRaw = try? self.engine.getConfigJson() {
                        self.config = AppConfigModel.decode(from: currentRaw)
                    } else {
                        self.config = current
                    }
                    self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
                    self.refreshSnapshotFromCore()
                }
            }
        }
    }

    private func applyLocalConfigSideEffects(
        previousAutomaticUpdates: String,
        previousShowNotifications: Bool
    ) {
        if self.config.platform.automaticUpdates != previousAutomaticUpdates {
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
        }
        if !previousShowNotifications && self.config.platform.showNotifications {
            Task { @MainActor [weak self] in
                await self?.requestNotificationPermissionInContextIfNeeded()
            }
        }
        notificationsDelivery.refreshCategories(language: effectiveLanguage)
        syncGlobalShortcutIfChanged()
    }

    @discardableResult
    func enqueueConfigMutation(_ operation: @escaping @MainActor () async -> Void) -> Task<Void, Never> {
        let previous = lastConfigMutationTask
        let task = Task { @MainActor in
            await previous?.value
            await operation()
        }
        lastConfigMutationTask = task
        return task
    }

    func toggleParticipating(undoManager: UndoManager? = nil) {
        // Rust Core `patch_config_json` wakes background sync when `participating` changes.
        updateConfig(
            undoManager: undoManager,
            actionName: L10n.t("menu.participating_only", language: effectiveLanguage)
        ) { $0.settings.participating.toggle() }
    }

    func validateSearchTokenInput(_ raw: String) -> String? {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        do {
            _ = try engine.validateSearchToken(raw: trimmed)
            return nil
        } catch {
            return L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func addSearchToken(raw: String, exclude: Bool, undoManager: UndoManager? = nil) -> String? {
        // Support pasting comma/newline separated tokens while keeping single quoted tokens intact.
        let candidates = Self.splitFilterTokenCandidates(raw)
        guard !candidates.isEmpty else { return nil }

        var validated: [String] = []
        for candidate in candidates {
            do {
                let canonical = try engine.validateSearchToken(raw: candidate)
                validated.append(canonical)
            } catch {
                return L10n.presentError(error, language: effectiveLanguage)
            }
        }

        updateConfig(
            undoManager: undoManager,
            actionName: L10n.t("filters.search_tokens", language: effectiveLanguage)
        ) { cfg in
            for canonical in validated {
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
        }
        return nil
    }

    /// Splits unquoted comma/newline lists of filter tokens without breaking quoted values like `repo:"Release notes"`.
    static func splitFilterTokenCandidates(_ raw: String) -> [String] {
        var result: [String] = []
        var current = ""
        var inQuotes = false
        for ch in raw {
            if ch == "\"" {
                inQuotes.toggle()
                current.append(ch)
            } else if !inQuotes && (ch == "," || ch == "\n") {
                let trimmed = current.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty {
                    result.append(trimmed)
                }
                current = ""
            } else {
                current.append(ch)
            }
        }
        let tail = current.trimmingCharacters(in: .whitespacesAndNewlines)
        if !tail.isEmpty {
            result.append(tail)
        }
        return result
    }

    func toggleLocalAccountFilter(_ accountId: String, undoManager: UndoManager? = nil) {
        let previous = localAccountFilters
        var next = localAccountFilters
        if let idx = next.firstIndex(of: accountId) {
            next.remove(at: idx)
        } else {
            next.append(accountId)
        }
        applyLocalAccountFilters(next, previous: previous, undoManager: undoManager)
    }

    private func applyLocalAccountFilters(
        _ next: [String],
        previous: [String],
        undoManager: UndoManager?
    ) {
        localAccountFilters = next
        pendingLocalAccountFilters = next
        localAccountFilterGeneration &+= 1
        let generation = localAccountFilterGeneration

        if let undoManager {
            undoManager.registerUndo(withTarget: self) { target in
                MainActor.assumeIsolated {
                    target.applyLocalAccountFilters(previous, previous: next, undoManager: undoManager)
                }
            }
            undoManager.setActionName(L10n.t("filters.accounts", language: effectiveLanguage))
        }

        Task { @MainActor [weak self] in
            guard let self else { return }
            do {
                try await self.engine.setLocalAccountFilters(accountIds: next)
                guard generation == self.localAccountFilterGeneration else { return }
                self.pendingLocalAccountFilters = nil
                self.lastErrorMessage = nil
                self.refreshSnapshotFromCore()
            } catch {
                guard generation == self.localAccountFilterGeneration else { return }
                self.pendingLocalAccountFilters = nil
                self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
                self.refreshSnapshotFromCore()
            }
        }
    }

    /// Clears ONLY the active Main Window search text without touching persistent `config.json` filter rules,
    /// immediately re-querying and restoring selection to the first visible notification when empty.
    func clearMainSearchOnly() {
        mainSearchDebounceTask?.cancel()
        mainSearchDebounceTask = nil
        suppressRequery = true
        mainSearchText = ""
        mainSearchScope = .currentView
        suppressRequery = false
        requeryVisibleNotifications(preserveAdjacentSelection: false)
        if selectedNotificationKeys.isEmpty {
            restoreOrSelectInitialMainItem()
        }
    }

    /// Clears ONLY the active Menu Bar Popover search text without touching persistent `config.json` filter rules.
    func clearPopoverSearchOnly() {
        popoverSearchDebounceTask?.cancel()
        popoverSearchDebounceTask = nil
        popoverSearchText = ""
    }

    /// Requests confirmation before wiping persistent portable filters from `config.json`;
    /// immediately clears transient search/scope filters without confirmation if no portable filters exist.
    func requestClearAllFilters(host: PresentationHost, undoManager: UndoManager? = nil) {
        if (config.filters.hasActivePortableFilters || config.settings.participating) && !snapshot.configStatus.readOnly {
            pendingConfirmation = .clearPortableFilters(filterCount: activeFilterCount, host: host)
        } else {
            clearAllFilters(undoManager: undoManager)
        }
    }

    func clearAllFilters(undoManager: UndoManager? = nil) {
        let readOnly = snapshot.configStatus.readOnly
        let hadLocalAccountFilters = !localAccountFilters.isEmpty || !engine.localAccountFilters().isEmpty
        let hadPortableFilters = config.filters.hasActivePortableFilters || config.settings.participating

        let prevConfig = self.config
        let prevLocalAccounts = self.localAccountFilters
        let prevMainSearch = self.mainSearchText
        let prevPopoverSearch = self.popoverSearchText
        let prevSidebar = self.sidebarSelection
        let prevCategory = self.activeCategory
        let prevScope = self.popoverScope

        mainSearchDebounceTask?.cancel()
        mainSearchDebounceTask = nil
        popoverSearchDebounceTask?.cancel()
        popoverSearchDebounceTask = nil

        suppressRequery = true
        mainSearchText = ""
        popoverSearchText = ""
        mainSearchScope = .currentView
        sidebarSelection = .inbox
        activeCategory = .all
        popoverScope = .all
        localAccountFilters = []
        suppressRequery = false

        if hadPortableFilters && !readOnly {
            var next = self.config
            next.filters = PortableFiltersModel()
            next.settings.participating = false
            if let patchJson = AppConfigModel.mergePatchJson(from: prevConfig, to: next) {
                configMutationGeneration &+= 1
                let generation = configMutationGeneration
                self.config = next
                enqueueConfigMutation { [weak self] in
                    guard let self else { return }
                    do {
                        let saved = try await self.engine.patchConfigJson(patchJson: patchJson)
                        if generation == self.configMutationGeneration {
                            self.config = AppConfigModel.decode(from: saved)
                            self.notificationsDelivery.refreshCategories(language: self.effectiveLanguage)
                            self.syncGlobalShortcutIfChanged()
                            self.refreshSnapshotFromCore()
                        }
                    } catch {
                        if generation == self.configMutationGeneration {
                            self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
                            self.refreshSnapshotFromCore()
                        }
                    }
                }
            }
        }

        if let undoManager, (hadPortableFilters || hadLocalAccountFilters || !prevMainSearch.isEmpty || !prevPopoverSearch.isEmpty) {
            let actionName = L10n.t("filters.clear_all", language: effectiveLanguage)
            undoManager.registerUndo(withTarget: self) { target in
                MainActor.assumeIsolated {
                    target.suppressRequery = true
                    target.mainSearchText = prevMainSearch
                    target.popoverSearchText = prevPopoverSearch
                    target.sidebarSelection = prevSidebar
                    target.activeCategory = prevCategory
                    target.popoverScope = prevScope
                    target.suppressRequery = false
                    if hadPortableFilters && !readOnly {
                        target.restoreConfigSnapshot(prevConfig, undoManager: nil, actionName: actionName)
                    }
                    if hadLocalAccountFilters {
                        target.applyLocalAccountFilters(prevLocalAccounts, previous: [], undoManager: nil)
                    } else {
                        target.refreshSnapshotFromCore()
                    }
                }
            }
            undoManager.setActionName(actionName)
        }

        if hadLocalAccountFilters {
            pendingLocalAccountFilters = []
            localAccountFilterGeneration &+= 1
            let generation = localAccountFilterGeneration
            Task { @MainActor [weak self] in
                guard let self else { return }
                do {
                    try await self.engine.setLocalAccountFilters(accountIds: [])
                    guard generation == self.localAccountFilterGeneration else { return }
                    self.pendingLocalAccountFilters = nil
                    self.lastErrorMessage = nil
                    self.refreshSnapshotFromCore()
                } catch {
                    guard generation == self.localAccountFilterGeneration else { return }
                    self.pendingLocalAccountFilters = nil
                    self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
                    self.refreshSnapshotFromCore()
                }
            }
        } else {
            refreshSnapshotFromCore()
        }
    }

    func configFilePath() -> String {
        engine.configPath()
    }

    func reloadConfig() async {
        let task = enqueueConfigMutation { [weak self] in
            guard let self else { return }
            do {
                let json = try await self.engine.reloadConfigJson()
                self.configMutationGeneration &+= 1
                self.config = AppConfigModel.decode(from: json)
                self.updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
                self.notificationsDelivery.refreshCategories(language: self.effectiveLanguage)
                self.syncGlobalShortcutIfChanged()
                self.refreshSnapshotFromCore()
                self.showTransientStatus(L10n.t("status.config_reloaded", language: self.effectiveLanguage))
            } catch {
                self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
            }
        }
        await task.value
    }

    func importGitifyConfig(path: String) async {
        let task = enqueueConfigMutation { [weak self] in
            guard let self else { return }
            do {
                let warnings = try await self.engine.importGitifyConfig(path: path)
                let json = try self.engine.getConfigJson()
                self.configMutationGeneration &+= 1
                self.config = AppConfigModel.decode(from: json)
                self.updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
                self.notificationsDelivery.refreshCategories(language: self.effectiveLanguage)
                self.syncGlobalShortcutIfChanged()
                self.refreshSnapshotFromCore()
                if warnings.isEmpty {
                    self.showTransientStatus(L10n.t("status.gitify_imported", language: self.effectiveLanguage))
                } else {
                    self.showTransientStatus(
                        L10n.plural("status.gitify_imported_warnings", count: warnings.count, language: self.effectiveLanguage)
                    )
                }
            } catch {
                self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
            }
        }
        await task.value
    }

    func requestResetSettings() {
        pendingConfirmation = .resetSettings
    }

    func requestResetConfigFile() {
        pendingConfirmation = .resetConfigFile
    }

    func resetSettings(undoManager: UndoManager? = nil) async {
        let previous = self.config
        let task = enqueueConfigMutation { [weak self] in
            guard let self else { return }
            do {
                let json = try await self.engine.resetSettings()
                self.configMutationGeneration &+= 1
                self.config = AppConfigModel.decode(from: json)
                self.updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
                self.notificationsDelivery.refreshCategories(language: self.effectiveLanguage)
                self.syncGlobalShortcutIfChanged()
                self.refreshSnapshotFromCore()
                self.showTransientStatus(L10n.t("status.settings_reset", language: self.effectiveLanguage))
                if let undoManager {
                    let name = L10n.t("settings.reset_settings", language: self.effectiveLanguage)
                    undoManager.registerUndo(withTarget: self) { target in
                        MainActor.assumeIsolated {
                            target.restoreConfigSnapshot(previous, undoManager: undoManager, actionName: name)
                        }
                    }
                    undoManager.setActionName(name)
                }
            } catch {
                self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
            }
        }
        await task.value
    }

    func resetConfigFile(undoManager: UndoManager? = nil) async {
        let previous = self.config
        let task = enqueueConfigMutation { [weak self] in
            guard let self else { return }
            do {
                let json = try await self.engine.resetConfigFile()
                self.configMutationGeneration &+= 1
                self.config = AppConfigModel.decode(from: json)
                self.updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
                self.notificationsDelivery.refreshCategories(language: self.effectiveLanguage)
                self.syncGlobalShortcutIfChanged()
                self.refreshSnapshotFromCore()
                self.showTransientStatus(L10n.t("status.config_reset", language: self.effectiveLanguage))
                if let undoManager {
                    let name = L10n.t("settings.reset_file", language: self.effectiveLanguage)
                    undoManager.registerUndo(withTarget: self) { target in
                        MainActor.assumeIsolated {
                            target.restoreConfigSnapshot(previous, undoManager: undoManager, actionName: name)
                        }
                    }
                    undoManager.setActionName(name)
                }
            } catch {
                self.lastErrorMessage = L10n.presentError(error, language: self.effectiveLanguage)
            }
        }
        await task.value
    }

    func fullReset() async {
        await flushPendingConfigMutations()
        do {
            try await engine.fullReset()
            let json = try engine.getConfigJson()
            self.configMutationGeneration &+= 1
            self.config = AppConfigModel.decode(from: json)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.removeAll()
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()

            suppressRequery = true
            mainSearchText = ""
            popoverSearchText = ""
            sidebarSelection = .inbox
            activeCategory = .all
            popoverScope = .all
            selectedNotificationKeys = []
            expandedPopoverNotificationKey = nil
            popoverSelectedKey = nil
            suppressRequery = false

            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func sendTestNotification() async {
        let result = await notificationsDelivery.sendTestNotification(
            language: effectiveLanguage,
            playSound: config.platform.playSound
        )
        osNotificationStatus = result.status
        switch result.outcome {
        case .delivered:
            lastErrorMessage = nil
            showTransientStatus(L10n.t("status.test_notification_sent", language: effectiveLanguage))
        case .blocked(let status):
            let key: String
            switch status {
            case .bannersDisabled:
                key = "error.notifications_banners_disabled"
            case .unbundled:
                key = "error.notifications_unbundled"
            default:
                key = "error.notifications_denied"
            }
            lastErrorMessage = L10n.t(key, language: effectiveLanguage)
        case .failed(let message):
            lastErrorMessage = message
        }
    }

    func toggleLaunchAtLogin(_ enabled: Bool) {
        defer { loginItemStatus = LoginItemController.currentStatus() }
        do {
            try LoginItemController.setEnabled(enabled)
        } catch {
            // macOS throws on first registration when user approval is pending in System Settings;
            // show the approval prompt instead of a frightening error if status became .requiresApproval.
            let updated = LoginItemController.currentStatus()
            if updated != .requiresApproval {
                lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
            }
        }
    }

    func syncGlobalShortcutIfChanged() {
        let rawAccel = config.platform.openShortcut
        let canonical = (try? ffiValidateShortcut(raw: rawAccel))?.canonical ?? rawAccel
        let desired = (config.platform.keyboardShortcut, canonical)
        if let last = lastShortcutConfig, last.enabled == desired.0, last.accelerator == desired.1 {
            return
        }
        lastShortcutConfig = desired

        guard desired.0 else {
            hotKeyManager.unregister()
            globalShortcutConflict = false
            return
        }
        guard (try? ffiValidateShortcut(raw: rawAccel)) != nil else {
            hotKeyManager.unregister()
            globalShortcutConflict = true
            return
        }
        guard Bundle.main.bundleURL.pathExtension == "app" else { return }
        let ok = hotKeyManager.register(accelerator: desired.1) { [weak self] in
            self?.onToggleMenuBarPopover?()
        }
        globalShortcutConflict = !ok
    }
}
