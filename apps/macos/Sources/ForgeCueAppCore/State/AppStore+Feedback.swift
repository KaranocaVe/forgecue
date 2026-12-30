import AppKit
import Foundation
import SwiftUI

// MARK: - Window Discovery, System Integration Polling, Toasts & Delayed-Commit Undo

public extension AppStore {
    func presentAddAccountSheet(
        forge: String = "github",
        hostname: String? = nil,
        host: AddAccountSheetHost
    ) {
        deferredSheetTask?.cancel()
        deferredSheetTask = nil

        if presentingHelpSheet {
            presentingHelpSheet = false
        }

        // Never stack a second modal sheet over an already open sheet across any host (`sheets.md › Best practices`).
        if let existing = addAccountSheetRequest {
            if existing.host == host {
                addAccountSheetRequest = AddAccountSheetRequest(forge: forge, hostname: hostname, host: host)
            }
            return
        }

        if host == .settings {
            openSettings(pane: .accounts)
            if onOpenSettings != nil {
                // Wait for the Settings NSWindow before attaching `.sheet(item:)` and abort cleanly
                // if it does not materialize instead of leaving stale sheet state behind.
                deferredSheetTask = Task { @MainActor [weak self] in
                    let windowReady = await Self.waitForSettingsWindowWithoutSheet()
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

    func dismissAddAccountSheet() {
        deferredSheetTask?.cancel()
        deferredSheetTask = nil
        cancelDeviceFlow()
        addAccountSheetRequest = nil
    }

    /// Must be called synchronously inside `applicationDidFinishLaunching` BEFORE any `await`
    /// so macOS never drops cold-launch notification clicks or quick-action responses.
    func installNotificationDelegateEarly() {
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
    func refreshSystemIntegrationStatuses() {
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
    func requestNotificationPermission() async {
        let status = await notificationsDelivery.requestAuthorization()
        osNotificationStatus = status
        if status == .authorized {
            lastErrorMessage = nil
            notificationsDelivery.syncBadgeCount(Int(snapshot.badgeCount))
        }
    }

    /// Requests notification permission ONLY in context (e.g., right after enrolling the first account
    /// or enabling banners in Settings), never on cold launch (`privacy.md › Requesting permission`).
    func requestNotificationPermissionInContextIfNeeded() async {
        guard config.platform.showNotifications else { return }
        let current = await notificationsDelivery.currentAuthorizationStatus()
        osNotificationStatus = current
        if current == .notDetermined {
            await requestNotificationPermission()
        }
    }

    func postAccessibilityAnnouncement(_ message: String) {
        let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        AccessibilityNotification.Announcement(trimmed).post()
    }

    func showTransientStatus(_ message: String, undoActionId: UUID? = nil, durationSeconds: Double = 3.0) {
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

    func dismissTransientStatus() {
        transientStatusTask?.cancel()
        transientStatusTask = nil
        transientToast = nil
    }

    func undoPendingCommit(id: UUID) {
        guard let entry = pendingCommits.removeValue(forKey: id) else { return }
        entry.task.cancel()
        if entry.undoManager?.isUndoing != true {
            entry.undoManager?.removeAllActions(withTarget: entry.undoToken)
        }
        pendingOptimisticHiddenKeys.subtract(entry.hiddenKeys)
        requeryAllSurfaces()
        restoreSelectionAfterUndo(restoredHiddenKeys: entry.hiddenKeys)
        showTransientStatus(
            L10n.f("status.undone", language: effectiveLanguage, entry.actionName),
            undoActionId: nil,
            durationSeconds: 2.5
        )
    }

    func flushPendingUndoCommits() async {
        let entries = Array(pendingCommits.values)
        for entry in entries {
            await entry.executeNow()
        }
    }
}

extension AppStore {
    private static func waitForSettingsWindowWithoutSheet() async -> Bool {
        if let app = NSApp, !app.windows.isEmpty {
            for _ in 0..<24 {
                if let win = app.windows.first(where: { win in
                    guard win.isVisible else { return false }
                    let id = (win.identifier?.rawValue ?? "").lowercased()
                    let cls = NSStringFromClass(type(of: win))
                    return id.contains("settings") || id.contains("preferences")
                        || cls.contains("Settings") || cls.contains("Preferences")
                }) {
                    if win.attachedSheet != nil {
                        return false
                    }
                    try? await Task.sleep(for: .milliseconds(30))
                    return !Task.isCancelled
                }
                try? await Task.sleep(for: .milliseconds(25))
                if Task.isCancelled { return false }
            }
            return false
        }
        try? await Task.sleep(for: .milliseconds(50))
        return !Task.isCancelled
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
        let undoToken = UndoCommitToken()
        pendingOptimisticHiddenKeys.formUnion(hiddenKeys)
        requeryAllSurfaces()

        let executeNow: @MainActor () async -> Void = { [weak self] in
            guard let self else { return }
            guard let entry = self.pendingCommits.removeValue(forKey: commitId) else { return }
            entry.task.cancel()
            entry.undoManager?.removeAllActions(withTarget: entry.undoToken)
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
            undoToken: undoToken,
            undoManager: undoManager,
            executeNow: executeNow
        )

        if let undoManager {
            undoManager.registerUndo(withTarget: undoToken) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.undoPendingCommit(id: commitId)
                }
            }
            undoManager.setActionName(actionName)
        }

        showTransientStatus(toastMessage, undoActionId: commitId, durationSeconds: delaySeconds + 0.25)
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
}
