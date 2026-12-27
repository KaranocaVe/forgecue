import ForgeCueFFI
import Foundation

// MARK: - Configuration, Filters, Shortcuts & Resets

public extension AppStore {
    func updateConfig(_ mutate: (inout AppConfigModel) -> Void) {
        let previousAutomaticUpdates = self.config.platform.automaticUpdates
        var next = self.config
        mutate(&next)
        guard next != self.config else { return }
        do {
            let saved = try engine.updateConfigJson(jsonStr: next.encodePretty())
            self.config = AppConfigModel.decode(from: saved)
            if self.config.platform.automaticUpdates != previousAutomaticUpdates {
                updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            }
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func toggleParticipating() {
        // Rust Core `update_config` wakes background sync when `participating` changes.
        updateConfig { $0.settings.participating.toggle() }
    }

    func addSearchToken(raw: String, exclude: Bool) -> String? {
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
            return L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func toggleLocalAccountFilter(_ accountId: String) {
        // Optimistically update the selection so rapid consecutive toggles never lose an item,
        // and await Core persistence before re-querying so empty `accountIds` never falls back to stale Core filters.
        var next = localAccountFilters
        if let idx = next.firstIndex(of: accountId) {
            next.remove(at: idx)
        } else {
            next.append(accountId)
        }
        localAccountFilters = next
        pendingLocalAccountFilters = next
        localAccountFilterGeneration &+= 1
        let generation = localAccountFilterGeneration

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

    func clearAllFilters() {
        let readOnly = snapshot.configStatus.readOnly
        let hadLocalAccountFilters = !localAccountFilters.isEmpty || !engine.localAccountFilters().isEmpty
        let hadPortableFilters = config.filters.hasActivePortableFilters

        suppressRequery = true
        searchText = ""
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

    func resetSettings() {
        do {
            let json = try engine.resetSettings()
            self.config = AppConfigModel.decode(from: json)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.settings_reset", language: effectiveLanguage))
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func resetConfigFile() {
        do {
            let json = try engine.resetConfigFile()
            self.config = AppConfigModel.decode(from: json)
            updater.applyAutomaticUpdatesPolicy(self.config.platform.automaticUpdates)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.config_reset", language: effectiveLanguage))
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
            sidebarSelection = .inbox
            activeCategory = .all
            popoverScope = .all
            selectedNotificationKey = nil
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
            playSound: config.platform.playSound,
            volume: config.platform.notificationVolume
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
