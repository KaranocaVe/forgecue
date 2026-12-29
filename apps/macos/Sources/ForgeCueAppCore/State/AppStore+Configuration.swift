import ForgeCueFFI
import Foundation

// MARK: - Configuration, Filters, Shortcuts, Undo & Resets

public extension AppStore {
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
        guard next != self.config else { return }
        do {
            let saved = try engine.updateConfigJson(jsonStr: next.encodePretty())
            self.config = AppConfigModel.decode(from: saved)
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
            refreshSnapshotFromCore()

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
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    private func restoreConfigSnapshot(
        _ snapshotConfig: AppConfigModel,
        undoManager: UndoManager?,
        actionName: String?
    ) {
        let current = self.config
        do {
            let saved = try engine.updateConfigJson(jsonStr: snapshotConfig.encodePretty())
            self.config = AppConfigModel.decode(from: saved)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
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
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func toggleParticipating(undoManager: UndoManager? = nil) {
        // Rust Core `update_config` wakes background sync when `participating` changes.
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
        if config.filters.hasActivePortableFilters && !snapshot.configStatus.readOnly {
            pendingConfirmation = .clearPortableFilters(filterCount: activeFilterCount, host: host)
        } else {
            clearAllFilters(undoManager: undoManager)
        }
    }

    func clearAllFilters(undoManager: UndoManager? = nil) {
        let readOnly = snapshot.configStatus.readOnly
        let hadLocalAccountFilters = !localAccountFilters.isEmpty || !engine.localAccountFilters().isEmpty
        let hadPortableFilters = config.filters.hasActivePortableFilters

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
            do {
                let saved = try engine.updateConfigJson(jsonStr: next.encodePretty())
                self.config = AppConfigModel.decode(from: saved)
                notificationsDelivery.refreshCategories(language: effectiveLanguage)
                syncGlobalShortcutIfChanged()
            } catch {
                self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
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

    func reloadConfig() {
        do {
            let json = try engine.reloadConfigJson()
            self.config = AppConfigModel.decode(from: json)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.config_reloaded", language: effectiveLanguage))
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func importGitifyConfig(path: String) {
        do {
            let warnings = try engine.importGitifyConfig(path: path)
            let json = try engine.getConfigJson()
            self.config = AppConfigModel.decode(from: json)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
            if warnings.isEmpty {
                showTransientStatus(L10n.t("status.gitify_imported", language: effectiveLanguage))
            } else {
                showTransientStatus(L10n.plural("status.gitify_imported_warnings", count: warnings.count, language: effectiveLanguage))
            }
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func requestResetSettings() {
        pendingConfirmation = .resetSettings
    }

    func requestResetConfigFile() {
        pendingConfirmation = .resetConfigFile
    }

    func resetSettings(undoManager: UndoManager? = nil) {
        let previous = self.config
        do {
            let json = try engine.resetSettings()
            self.config = AppConfigModel.decode(from: json)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.settings_reset", language: effectiveLanguage))
            if let undoManager {
                let name = L10n.t("settings.reset_settings", language: effectiveLanguage)
                undoManager.registerUndo(withTarget: self) { target in
                    MainActor.assumeIsolated {
                        target.restoreConfigSnapshot(previous, undoManager: undoManager, actionName: name)
                    }
                }
                undoManager.setActionName(name)
            }
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func resetConfigFile(undoManager: UndoManager? = nil) {
        let previous = self.config
        do {
            let json = try engine.resetConfigFile()
            self.config = AppConfigModel.decode(from: json)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.config_reset", language: effectiveLanguage))
            if let undoManager {
                let name = L10n.t("settings.reset_file", language: effectiveLanguage)
                undoManager.registerUndo(withTarget: self) { target in
                    MainActor.assumeIsolated {
                        target.restoreConfigSnapshot(previous, undoManager: undoManager, actionName: name)
                    }
                }
                undoManager.setActionName(name)
            }
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func fullReset() async {
        do {
            try await engine.fullReset()
            let json = try engine.getConfigJson()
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
        let desired = (config.platform.keyboardShortcut, config.platform.openShortcut)
        if let last = lastShortcutConfig, last.enabled == desired.0, last.accelerator == desired.1 {
            return
        }
        lastShortcutConfig = desired

        guard desired.0 else {
            hotKeyManager.unregister()
            globalShortcutConflict = false
            return
        }
        guard Bundle.main.bundleURL.pathExtension == "app" else { return }
        let ok = hotKeyManager.register(accelerator: desired.1) { [weak self] in
            self?.onToggleMenuBarPopover?()
        }
        globalShortcutConflict = !ok
    }
}
