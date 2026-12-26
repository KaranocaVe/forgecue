import AppKit
import ForgeCueFFI
import Foundation

// MARK: - Notification Sync, Triage & URL Actions

public extension AppStore {
    func refreshNow(force: Bool = true) async {
        lastErrorMessage = nil
        dismissedSsoBanner = false
        do {
            self.snapshot = try await engine.refresh(force: force, cancel: nil)
            self.facetCounts = FacetCountsModel(ffi: engine.facetCounts())
            self.rebuildSnapshotIndexes()
            self.requeryAllSurfaces()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func markAsRead(accountId: String, ids: [String]) async {
        do {
            let report = try await engine.markAsRead(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                self.lastErrorMessage = L10n.errorDescription(err.kind, language: effectiveLanguage)
            } else {
                self.lastErrorMessage = nil
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func markAsDone(accountId: String, ids: [String]) async {
        do {
            let report = try await engine.markAsDone(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                self.lastErrorMessage = L10n.errorDescription(err.kind, language: effectiveLanguage)
            } else {
                self.lastErrorMessage = nil
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    /// Explicitly resolve remote issues/alerts on providers that support remote resolve (e.g., Sentry).
    func resolveNotifications(accountId: String, ids: [String]) async {
        do {
            let report = try await engine.resolveNotifications(accountId: accountId, notificationIds: ids, cancel: nil)
            if let err = report.firstError {
                self.lastErrorMessage = L10n.errorDescription(err.kind, language: effectiveLanguage)
            } else {
                self.lastErrorMessage = nil
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func markRepository(accountId: String, repoFullName: String, asDone: Bool) async {
        do {
            let report = try await engine.markRepository(
                accountId: accountId,
                repositoryFullName: repoFullName,
                asDone: asDone,
                cancel: nil
            )
            if let err = report.firstError {
                self.lastErrorMessage = L10n.errorDescription(err.kind, language: effectiveLanguage)
            } else {
                self.lastErrorMessage = nil
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func markAllRead() async {
        do {
            let report = try await engine.markAll(asDone: false, cancel: nil)
            if let err = report.firstError {
                self.lastErrorMessage = L10n.errorDescription(err.kind, language: effectiveLanguage)
            } else {
                self.lastErrorMessage = nil
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func unsubscribe(accountId: String, notificationId: String) async {
        do {
            try await engine.unsubscribe(accountId: accountId, notificationId: notificationId, cancel: nil)
            self.lastErrorMessage = nil
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func openNotification(accountId: String, notificationId: String) async {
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
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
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
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func openExternalUrl(_ raw: String) {
        guard let url = URL(string: raw),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http"
        else { return }
        let openConfig = NSWorkspace.OpenConfiguration()
        openConfig.activates = (config.platform.openLinks.uppercased() != "BACKGROUND")
        NSWorkspace.shared.open(url, configuration: openConfig)
    }

    // Selected-notification command helpers (MainInboxView toolbar & active-surface SwiftUI Commands)

    func openSelectedNotification() {
        guard let item = selectedNotification else { return }
        Task { await openNotification(accountId: item.accountId, notificationId: item.id) }
    }

    func copySelectedNotificationLink() {
        guard let item = selectedNotification else { return }
        Task { await copyShareableLink(accountId: item.accountId, notificationId: item.id) }
    }

    func markSelectedAsRead() {
        guard let item = selectedNotification, item.unread else { return }
        Task { await markAsRead(accountId: item.accountId, ids: [item.id]) }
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
    /// account's `doneSemantics == "delete_remote"` (e.g., Gotify `DELETE /message/{id}`).
    func requestMarkAsDone(accountId: String, ids: [String], title: String) {
        if PresentationMapping.isDestructiveDone(account(for: accountId)) {
            pendingRemoteDelete = PendingRemoteDelete(
                accountId: accountId,
                notificationIds: ids,
                displayTitle: title
            )
            return
        }
        Task { await markAsDone(accountId: accountId, ids: ids) }
    }

    func confirmPendingRemoteDelete() async {
        guard let pending = pendingRemoteDelete else { return }
        pendingRemoteDelete = nil
        await markAsDone(accountId: pending.accountId, ids: pending.notificationIds)
    }

    func markSelectedAsDone() {
        guard let item = selectedNotification,
              PresentationMapping.canMarkAsDone(item, account: account(for: item.accountId))
        else { return }
        requestMarkAsDone(accountId: item.accountId, ids: [item.id], title: item.title)
    }

    func unsubscribeSelected() {
        guard let item = selectedNotification,
              account(for: item.accountId)?.capabilities.unsubscribeThread == true
        else { return }
        Task { await unsubscribe(accountId: item.accountId, notificationId: item.id) }
    }

    func resolveSelectedNotification() {
        guard let item = selectedNotification,
              account(for: item.accountId)?.capabilities.remoteResolve == true
        else { return }
        Task { await resolveNotifications(accountId: item.accountId, ids: [item.id]) }
    }

    func markActiveAsDone() {
        guard let item = activeActionNotification,
              PresentationMapping.canMarkAsDone(item, account: account(for: item.accountId))
        else { return }
        requestMarkAsDone(accountId: item.accountId, ids: [item.id], title: item.title)
    }

    func unsubscribeActive() {
        guard let item = activeActionNotification,
              account(for: item.accountId)?.capabilities.unsubscribeThread == true
        else { return }
        Task { await unsubscribe(accountId: item.accountId, notificationId: item.id) }
    }

    func resolveActiveNotification() {
        guard let item = activeActionNotification,
              account(for: item.accountId)?.capabilities.remoteResolve == true
        else { return }
        Task { await resolveNotifications(accountId: item.accountId, ids: [item.id]) }
    }
}
