import ForgeCueFFI
import Foundation

// MARK: - Configuration, Filters, Shortcuts & Resets

public extension AppStore {
    func updateConfig(_ mutate: (inout AppConfigModel) -> Void) {
        var next = self.config
        mutate(&next)
        guard next != self.config else { return }
        do {
            let saved = try engine.updateConfigJson(jsonStr: next.encodePretty())
            self.config = AppConfigModel.decode(from: saved)
            notificationsDelivery.refreshCategories(language: effectiveLanguage)
            syncGlobalShortcutIfChanged()
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func toggleParticipating() {
        updateConfig { $0.settings.participating.toggle() }
        Task { await refreshNow(force: true) }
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
        // Optimistically update on MainActor so rapid consecutive toggles never lose an item
        var next = localAccountFilters
        if let idx = next.firstIndex(of: accountId) {
            next.remove(at: idx)
        } else {
            next.append(accountId)
        }
        localAccountFilters = next
        requeryAllSurfaces()

        Task {
            do {
                try await engine.setLocalAccountFilters(accountIds: next)
            } catch {
                self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
                refreshSnapshotFromCore()
            }
        }
    }

    func clearAllFilters() {
        suppressRequery = true
        searchText = ""
        sidebarSelection = .inbox
        activeCategory = .all
        popoverScope = .all
        localAccountFilters = []
        suppressRequery = false

        if config.filters.hasActivePortableFilters {
            updateConfig { $0.filters = PortableFiltersModel() }
        } else {
            requeryAllSurfaces()
        }
        Task {
            do {
                try await engine.setLocalAccountFilters(accountIds: [])
                refreshSnapshotFromCore()
            } catch {
                self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
            }
        }
    }

    func configFilePath() -> String {
        engine.configPath()
    }

    func reloadConfig() {
        do {
            let json = try engine.reloadConfigJson()
            self.config = AppConfigModel.decode(from: json)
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

    func sendTestNotification() {
        notificationsDelivery.sendTestNotification(
            language: effectiveLanguage,
            playSound: config.platform.playSound,
            volume: config.platform.notificationVolume
        )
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
