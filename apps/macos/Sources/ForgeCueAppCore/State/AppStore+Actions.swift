import AppKit
import ForgeCueFFI
import Foundation

// MARK: - Notification Sync, Triage, Multi-Selection & URL Actions

public extension AppStore {
    func refreshNow(force: Bool = true) async {
        lastErrorMessage = nil
        lastErrorWasFromGlobalStatus = false
        dismissedSsoBanner = false
        do {
            self.snapshot = try await engine.refresh(force: force, cancel: nil)
            self.activeGlobalError = self.snapshot.globalError
            self.facetCounts = FacetCountsModel(ffi: engine.facetCounts())
            self.rebuildSnapshotIndexes()
            self.requeryAllSurfaces()
            self.notificationsDelivery.syncBadgeCount(Int(snapshot.badgeCount))
            self.postAccessibilityAnnouncement(L10n.t("status.up_to_date", language: effectiveLanguage))
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    func markAsRead(accountId: String, ids: [String]) async {
        let keys = Set(ids.map { "\(accountId):\($0)" })
        guard inFlightNotificationKeys.isDisjoint(with: keys) else { return }
        inFlightNotificationKeys.formUnion(keys)
        defer { inFlightNotificationKeys.subtract(keys) }

        do {
            let report = try await engine.markAsRead(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                let msg = L10n.errorDescription(err.kind, language: effectiveLanguage)
                self.lastErrorMessage = msg
                self.postAccessibilityAnnouncement(msg)
            } else {
                self.lastErrorMessage = nil
                self.postAccessibilityAnnouncement(L10n.t("status.marked_read", language: effectiveLanguage))
            }
            refreshSnapshotFromCore()
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    func markAsDone(accountId: String, ids: [String]) async {
        let keys = Set(ids.map { "\(accountId):\($0)" })
        guard inFlightNotificationKeys.isDisjoint(with: keys) else { return }
        inFlightNotificationKeys.formUnion(keys)
        defer { inFlightNotificationKeys.subtract(keys) }

        do {
            let report = try await engine.markAsDone(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                let msg = L10n.errorDescription(err.kind, language: effectiveLanguage)
                self.lastErrorMessage = msg
                self.postAccessibilityAnnouncement(msg)
            } else {
                self.lastErrorMessage = nil
            }
            refreshSnapshotFromCore()
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    /// Explicitly resolve remote issues/alerts on providers that support remote resolve (e.g., Sentry).
    func resolveNotifications(accountId: String, ids: [String]) async {
        let keys = Set(ids.map { "\(accountId):\($0)" })
        guard inFlightNotificationKeys.isDisjoint(with: keys) else { return }
        inFlightNotificationKeys.formUnion(keys)
        defer { inFlightNotificationKeys.subtract(keys) }

        do {
            let report = try await engine.resolveNotifications(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                let msg = L10n.errorDescription(err.kind, language: effectiveLanguage)
                self.lastErrorMessage = msg
                self.postAccessibilityAnnouncement(msg)
            } else {
                self.lastErrorMessage = nil
            }
            refreshSnapshotFromCore()
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    func markRepository(accountId: String, repoFullName: String, asDone: Bool) async {
        let repoKey = "\(accountId):\(repoFullName)"
        guard !inFlightRepoKeys.contains(repoKey) else { return }
        inFlightRepoKeys.insert(repoKey)
        defer { inFlightRepoKeys.remove(repoKey) }

        do {
            let report = try await engine.markRepository(
                accountId: accountId,
                repositoryFullName: repoFullName,
                asDone: asDone,
                cancel: nil
            )
            if let err = report.firstError {
                let msg = L10n.errorDescription(err.kind, language: effectiveLanguage)
                self.lastErrorMessage = msg
                self.postAccessibilityAnnouncement(msg)
            } else {
                self.lastErrorMessage = nil
                showTransientStatus(
                    L10n.t(asDone ? "status.repo_marked_done" : "status.repo_marked_read", language: effectiveLanguage)
                )
            }
            refreshSnapshotFromCore()
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    /// Schedules an optimistic, undoable repository-level Done operation (`undo-and-redo.md`).
    func requestMarkRepository(
        accountId: String,
        repoFullName: String,
        asDone: Bool,
        undoManager: UndoManager? = nil
    ) {
        if !asDone {
            Task { await markRepository(accountId: accountId, repoFullName: repoFullName, asDone: false) }
            return
        }
        let matchingKeys = Set(
            (visibleNotifications + popoverItems)
                .filter { $0.accountId == accountId && $0.repoFullName == repoFullName }
                .map(\.compositeKey)
        )
        let actionName = L10n.t("action.mark_group_done", language: effectiveLanguage)
        let toastMsg = L10n.f(
            "status.repo_marked_done_name",
            language: effectiveLanguage,
            PresentationMapping.displayContainerName(repoFullName)
        )
        enqueueUndoableMutation(
            actionName: actionName,
            toastMessage: toastMsg,
            hiddenKeys: matchingKeys,
            undoManager: undoManager
        ) { [weak self] in
            await self?.markRepository(accountId: accountId, repoFullName: repoFullName, asDone: true)
        }
    }

    /// Requests explicit confirmation before marking all unread notifications across all accounts as read.
    func requestMarkAllRead(host: PresentationHost) {
        let unread = Int(snapshot.unreadCount)
        guard unread > 0, !isMarkingAllRead else { return }
        pendingConfirmation = .markAllRead(unreadCount: unread, host: host)
    }

    func markAllRead() async {
        guard !isMarkingAllRead else { return }
        isMarkingAllRead = true
        defer { isMarkingAllRead = false }

        do {
            let report = try await engine.markAll(asDone: false, cancel: nil)
            if let err = report.firstError {
                let msg = L10n.errorDescription(err.kind, language: effectiveLanguage)
                self.lastErrorMessage = msg
                self.postAccessibilityAnnouncement(msg)
            } else {
                self.lastErrorMessage = nil
                showTransientStatus(L10n.t("status.all_marked_read", language: effectiveLanguage))
            }
            refreshSnapshotFromCore()
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    func unsubscribe(accountId: String, notificationId: String) async {
        let key = "\(accountId):\(notificationId)"
        guard !inFlightNotificationKeys.contains(key) else { return }
        inFlightNotificationKeys.insert(key)
        defer { inFlightNotificationKeys.remove(key) }

        do {
            try await engine.unsubscribe(accountId: accountId, notificationId: notificationId, cancel: nil)
            self.lastErrorMessage = nil
            refreshSnapshotFromCore()
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    func openNotification(accountId: String, notificationId: String) async {
        let key = "\(accountId):\(notificationId)"
        guard !inFlightNotificationKeys.contains(key) else { return }
        inFlightNotificationKeys.insert(key)
        defer { inFlightNotificationKeys.remove(key) }

        do {
            // Core resolves the referrer-tagged URL, opens it via SystemUrlOpener honoring
            // `openLinks` (foreground/background), and marks it read/done per settings.
            _ = try await engine.openNotification(
                accountId: accountId,
                notificationId: notificationId,
                cancel: nil
            )
            self.lastErrorMessage = nil
            refreshSnapshotFromCore()
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    func copyShareableLink(accountId: String, notificationId: String) async {
        do {
            let link = try await engine.resolveNotificationUrl(
                accountId: accountId,
                notificationId: notificationId,
                shareable: true,
                cancel: nil
            )
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(link, forType: .string)
            self.lastErrorMessage = nil
            showTransientStatus(L10n.t("status.link_copied", language: effectiveLanguage))
        } catch {
            let msg = L10n.presentError(error, language: effectiveLanguage)
            self.lastErrorMessage = msg
            self.postAccessibilityAnnouncement(msg)
        }
    }

    /// Opens an external HTTP(S) URL. Pass `forceForeground: true` for interactive authentication
    /// flows (e.g., OAuth Device Flow) that must always surface the browser even under Background mode.
    func openExternalUrl(_ raw: String, forceForeground: Bool = false) {
        guard let url = URL(string: raw),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http"
        else { return }
        let openConfig = NSWorkspace.OpenConfiguration()
        openConfig.activates = forceForeground || (config.platform.openLinks.uppercased() != "BACKGROUND")
        NSWorkspace.shared.open(url, configuration: openConfig)
    }

    // MARK: - Multi-Selection Batch Action Helpers

    func notifications(forKeys keys: Set<String>) -> [FfiNotification] {
        guard !keys.isEmpty else { return [] }
        let mainMatches = visibleNotifications.filter { keys.contains($0.compositeKey) }
        if !mainMatches.isEmpty {
            return mainMatches
        }
        return popoverItems.filter { keys.contains($0.compositeKey) }
    }

    func openNotifications(_ items: [FfiNotification]) {
        guard !items.isEmpty else { return }
        // Guard against opening an unbounded storm of tabs on accidental Select-All + Return.
        let targets = Array(items.prefix(10))
        Task {
            for item in targets {
                await openNotification(accountId: item.accountId, notificationId: item.id)
            }
        }
    }

    func copyShareableLinks(_ items: [FfiNotification]) {
        guard !items.isEmpty else { return }
        if items.count == 1, let single = items.first {
            Task { await copyShareableLink(accountId: single.accountId, notificationId: single.id) }
            return
        }
        Task {
            var resolved: [String] = []
            resolved.reserveCapacity(items.count)
            for item in items {
                if let url = try? await engine.resolveNotificationUrl(
                    accountId: item.accountId,
                    notificationId: item.id,
                    shareable: true,
                    cancel: nil
                ) {
                    resolved.append(url)
                } else if !item.htmlUrl.isEmpty {
                    resolved.append(item.htmlUrl)
                }
            }
            guard !resolved.isEmpty else { return }
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(resolved.joined(separator: "\n"), forType: .string)
            self.lastErrorMessage = nil
            showTransientStatus(L10n.plural("status.links_copied", count: resolved.count, language: effectiveLanguage))
        }
    }

    func markNotificationsAsRead(_ items: [FfiNotification]) {
        let unread = items.filter(\.unread)
        guard !unread.isEmpty else { return }
        let grouped = Dictionary(grouping: unread, by: \.accountId)
        Task {
            for (aid, group) in grouped {
                await markAsRead(accountId: aid, ids: group.map(\.id))
            }
        }
    }

    func requestMarkNotificationsAsDone(
        _ items: [FfiNotification],
        host: PresentationHost,
        undoManager: UndoManager? = nil
    ) {
        let eligible = items.filter { PresentationMapping.canMarkAsDone($0, account: account(for: $0.accountId)) }
        guard !eligible.isEmpty else { return }

        let destructive = eligible.filter { PresentationMapping.isDestructiveDone(account(for: $0.accountId)) }
        let safe = eligible.filter { !PresentationMapping.isDestructiveDone(account(for: $0.accountId)) }

        if !destructive.isEmpty {
            var accountOrder: [String] = []
            var idsByAccount: [String: [String]] = [:]
            for item in destructive {
                if idsByAccount[item.accountId] == nil {
                    accountOrder.append(item.accountId)
                }
                idsByAccount[item.accountId, default: []].append(item.id)
            }
            let groups = accountOrder.compactMap { aid -> PendingRemoteDeleteGroup? in
                guard let ids = idsByAccount[aid], !ids.isEmpty else { return nil }
                return PendingRemoteDeleteGroup(accountId: aid, notificationIds: ids)
            }
            let totalCount = destructive.count
            let title = totalCount == 1
                ? destructive[0].title
                : L10n.plural("alert.delete_remote.batch_title", count: totalCount, language: effectiveLanguage)
            pendingRemoteDelete = PendingRemoteDelete(
                groups: groups,
                displayTitle: title,
                host: host
            )
            // Defer safe items until the blocking modal confirmation resolves so their 4.5s
            // Undo timer never expires silently behind the alert (and Cancel leaves them intact).
            pendingDeferredSafeDone = safe.isEmpty ? nil : (items: safe, undoManager: undoManager)
            return
        }

        if !safe.isEmpty {
            enqueueSafeDoneBatch(safe, undoManager: undoManager)
        }
    }

    private func enqueueSafeDoneBatch(_ safe: [FfiNotification], undoManager: UndoManager?) {
        let grouped = Dictionary(grouping: safe, by: \.accountId)
        let hiddenKeys = Set(safe.map(\.compositeKey))
        let firstAccount = account(for: safe[0].accountId)
        let allDismiss = safe.allSatisfy {
            account(for: $0.accountId)?.capabilities.doneSemantics == "local_dismiss"
        }
        let actionName: String = if safe.count == 1 {
            L10n.doneActionLabel(capabilities: firstAccount?.capabilities, language: effectiveLanguage)
        } else if allDismiss {
            L10n.t("action.dismiss_item", language: effectiveLanguage)
        } else {
            L10n.t("action.mark_done", language: effectiveLanguage)
        }
        let toastMsg = safe.count == 1
            ? L10n.t(
                firstAccount?.capabilities.doneSemantics == "local_dismiss"
                    ? "status.dismissed"
                    : "status.marked_done",
                language: effectiveLanguage
            )
            : L10n.plural("status.marked_done_batch", count: safe.count, language: effectiveLanguage)

        enqueueUndoableMutation(
            actionName: actionName,
            toastMessage: toastMsg,
            hiddenKeys: hiddenKeys,
            undoManager: undoManager
        ) { [weak self] in
            guard let self else { return }
            for (aid, group) in grouped {
                await self.markAsDone(accountId: aid, ids: group.map(\.id))
            }
        }
    }

    func requestUnsubscribeNotifications(
        _ items: [FfiNotification],
        undoManager: UndoManager? = nil
    ) {
        let eligible = items.filter { account(for: $0.accountId)?.capabilities.unsubscribeThread == true }
        guard !eligible.isEmpty else { return }
        let hiddenKeys = config.settings.markAsDoneOnUnsubscribe ? Set(eligible.map(\.compositeKey)) : []
        let actionName = L10n.t("action.unsubscribe", language: effectiveLanguage)
        let toastMsg = eligible.count == 1
            ? L10n.t("status.unsubscribed", language: effectiveLanguage)
            : L10n.plural("status.unsubscribed_batch", count: eligible.count, language: effectiveLanguage)

        enqueueUndoableMutation(
            actionName: actionName,
            toastMessage: toastMsg,
            hiddenKeys: hiddenKeys,
            undoManager: undoManager
        ) { [weak self] in
            guard let self else { return }
            for item in eligible {
                await self.unsubscribe(accountId: item.accountId, notificationId: item.id)
            }
        }
    }

    func requestResolveNotifications(
        _ items: [FfiNotification],
        undoManager: UndoManager? = nil
    ) {
        let eligible = items.filter { account(for: $0.accountId)?.capabilities.remoteResolve == true }
        guard !eligible.isEmpty else { return }
        let grouped = Dictionary(grouping: eligible, by: \.accountId)
        let hiddenKeys = Set(eligible.map(\.compositeKey))
        let actionName = L10n.t("action.resolve_remote", language: effectiveLanguage)
        let toastMsg = eligible.count == 1
            ? L10n.t("status.resolved_remote", language: effectiveLanguage)
            : L10n.plural("status.resolved_remote_batch", count: eligible.count, language: effectiveLanguage)

        enqueueUndoableMutation(
            actionName: actionName,
            toastMessage: toastMsg,
            hiddenKeys: hiddenKeys,
            undoManager: undoManager
        ) { [weak self] in
            guard let self else { return }
            for (aid, group) in grouped {
                await self.resolveNotifications(accountId: aid, ids: group.map(\.id))
            }
        }
    }

    // Selected-notification command helpers (MainInboxView toolbar & active-surface SwiftUI Commands)

    func openSelectedNotification() {
        openNotifications(selectedNotifications)
    }

    func copySelectedNotificationLink() {
        copyShareableLinks(selectedNotifications)
    }

    func markSelectedAsRead() {
        markNotificationsAsRead(selectedNotifications)
    }

    func openActiveNotification() {
        guard let item = activeActionNotification else { return }
        Task { await openNotification(accountId: item.accountId, notificationId: item.id) }
    }

    func copyActiveNotificationLink() {
        guard let item = activeActionNotification else { return }
        Task { await copyShareableLink(accountId: item.accountId, notificationId: item.id) }
    }

    func markActiveAsRead() {
        guard let item = activeActionNotification, item.unread else { return }
        Task { await markAsRead(accountId: item.accountId, ids: [item.id]) }
    }

    /// Safety-aware Done/Dismiss/Delete entry point: requires explicit user confirmation when the
    /// account's `capabilities.isDestructiveDone == true` (e.g., Gotify `DELETE /message/{id}`), and
    /// uses an optimistic 4.5s Undo window (`⌘Z` + Toast Undo) for all non-destructive Done actions.
    func requestMarkAsDone(
        accountId: String,
        ids: [String],
        title: String,
        host: PresentationHost = .mainWindow,
        undoManager: UndoManager? = nil
    ) {
        if PresentationMapping.isDestructiveDone(account(for: accountId)) {
            pendingRemoteDelete = PendingRemoteDelete(
                accountId: accountId,
                notificationIds: ids,
                displayTitle: title,
                host: host
            )
            return
        }
        let hiddenKeys = Set(ids.map { "\(accountId):\($0)" })
        let acct = account(for: accountId)
        let actionName = L10n.doneActionLabel(capabilities: acct?.capabilities, language: effectiveLanguage)
        let toastMsg = ids.count == 1
            ? L10n.t(
                acct?.capabilities.doneSemantics == "local_dismiss" ? "status.dismissed" : "status.marked_done",
                language: effectiveLanguage
            )
            : L10n.plural("status.marked_done_batch", count: ids.count, language: effectiveLanguage)
        enqueueUndoableMutation(
            actionName: actionName,
            toastMessage: toastMsg,
            hiddenKeys: hiddenKeys,
            undoManager: undoManager
        ) { [weak self] in
            await self?.markAsDone(accountId: accountId, ids: ids)
        }
    }

    func confirmPendingRemoteDelete() async {
        guard let pending = pendingRemoteDelete else { return }
        let deferredSafe = pendingDeferredSafeDone
        pendingDeferredSafeDone = nil
        pendingRemoteDelete = nil
        for group in pending.groups {
            await markAsDone(accountId: group.accountId, ids: group.notificationIds)
        }
        if let deferredSafe, !deferredSafe.items.isEmpty {
            enqueueSafeDoneBatch(deferredSafe.items, undoManager: deferredSafe.undoManager)
        }
    }

    func confirmPendingAction(undoManager: UndoManager? = nil) async {
        guard let pending = pendingConfirmation else { return }
        pendingConfirmation = nil
        switch pending {
        case .markAllRead:
            await markAllRead()
        case .resetSettings:
            await resetSettings(undoManager: undoManager)
        case .resetConfigFile:
            await resetConfigFile(undoManager: undoManager)
        case .clearPortableFilters:
            clearAllFilters(undoManager: undoManager)
        }
    }

    func markSelectedAsDone(undoManager: UndoManager? = nil) {
        requestMarkNotificationsAsDone(selectedNotifications, host: .mainWindow, undoManager: undoManager)
    }

    func unsubscribeSelected(undoManager: UndoManager? = nil) {
        requestUnsubscribeNotifications(selectedNotifications, undoManager: undoManager)
    }

    func resolveSelectedNotification(undoManager: UndoManager? = nil) {
        requestResolveNotifications(selectedNotifications, undoManager: undoManager)
    }

    func markActiveAsDone(undoManager: UndoManager? = nil) {
        guard let item = activeActionNotification,
              PresentationMapping.canMarkAsDone(item, account: account(for: item.accountId))
        else { return }
        requestMarkAsDone(
            accountId: item.accountId,
            ids: [item.id],
            title: item.title,
            host: isMenuBarPopoverActive ? .menuBarPopover : .mainWindow,
            undoManager: undoManager
        )
    }

    func unsubscribeActive(undoManager: UndoManager? = nil) {
        guard let item = activeActionNotification else { return }
        requestUnsubscribeNotifications([item], undoManager: undoManager)
    }

    func resolveActiveNotification(undoManager: UndoManager? = nil) {
        guard let item = activeActionNotification else { return }
        requestResolveNotifications([item], undoManager: undoManager)
    }
}
