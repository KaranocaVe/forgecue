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
                // Deterministically wait for the Settings NSWindow via WindowRegistry (zero sleep-polling)
                // and abort cleanly if it does not materialize or already hosts an attached sheet.
                deferredSheetTask = Task { @MainActor [weak self] in
                    guard let self else { return }
                    let windowReady = await self.waitForSettingsWindowReady()
                    guard !Task.isCancelled, windowReady else {
                        self.deferredSheetTask = nil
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
        undoCoordinator.showTransientStatus(
            message,
            undoActionId: undoActionId,
            durationSeconds: durationSeconds
        )
    }

    func dismissTransientStatus() {
        undoCoordinator.dismissTransientStatus()
    }

    func undoPendingCommit(id: UUID) {
        undoCoordinator.undoPendingCommit(id: id)
    }

    func flushPendingUndoCommits() async {
        await undoCoordinator.flushPendingCommits()
    }
}

extension AppStore {
    private func waitForSettingsWindowReady() async -> Bool {
        if let existing = windowRegistry.window(for: .settings) {
            guard existing.attachedSheet == nil else { return false }
            await Task.yield()
            return !Task.isCancelled && existing.attachedSheet == nil
        }
        let isLiveAppSession = (NSApp?.windows.isEmpty == false) || windowRegistry.hasAnyRegisteredWindow
        if isLiveAppSession {
            guard let win = await windowRegistry.awaitWindow(for: .settings, timeout: .milliseconds(600)) else {
                return false
            }
            guard win.attachedSheet == nil else { return false }
            await Task.yield()
            return !Task.isCancelled && win.attachedSheet == nil
        }
        // Headless unit test without an AppKit WindowServer: yield briefly so deferred presentation
        // and cancellation before delivery remain observable.
        try? await Task.sleep(for: .milliseconds(25))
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
        undoCoordinator.enqueueUndoableMutation(
            actionName: actionName,
            toastMessage: toastMessage,
            hiddenKeys: hiddenKeys,
            undoManager: undoManager,
            delaySeconds: delaySeconds,
            perform: perform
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
}
