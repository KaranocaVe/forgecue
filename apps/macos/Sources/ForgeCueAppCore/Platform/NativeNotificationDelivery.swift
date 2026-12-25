import AppKit
import ForgeCueFFI
import Foundation
import UserNotifications

/// Native macOS `UserNotifications` delivery and quick-action handler.
/// Safely no-ops in headless `swift test` runs without a bundled `.app` identifier.
@MainActor
public final class NativeNotificationDelivery: NSObject, UNUserNotificationCenterDelegate {
    private static let archiveCategoryId = "FORGECUE_NOTIF_ARCHIVE"
    private static let dismissCategoryId = "FORGECUE_NOTIF_DISMISS"
    private static let readOnlyCategoryId = "FORGECUE_NOTIF_READ_ONLY"
    private static let markReadActionId = "FORGECUE_MARK_AS_READ"
    private static let markDoneActionId = "FORGECUE_MARK_AS_DONE"
    private static let summaryIdentifier = "forgecue.summary"

    private var onMarkAsRead: (@MainActor (String, String) async -> Void)?
    private var onMarkAsDone: (@MainActor (String, String) async -> Void)?
    private var onOpenNotification: (@MainActor (String, String) async -> Void)?
    private var onShowInbox: (@MainActor () -> Void)?
    private var publishedIds: Set<String> = []
    private var configuredLanguage: AppLanguage?

    private var isBundledApp: Bool {
        Bundle.main.bundleURL.pathExtension == "app" && Bundle.main.bundleIdentifier != nil
    }

    public func configure(
        language: AppLanguage,
        onMarkAsRead: @escaping @MainActor (String, String) async -> Void,
        onMarkAsDone: @escaping @MainActor (String, String) async -> Void,
        onOpenNotification: @escaping @MainActor (String, String) async -> Void,
        onShowInbox: @escaping @MainActor () -> Void
    ) {
        self.onMarkAsRead = onMarkAsRead
        self.onMarkAsDone = onMarkAsDone
        self.onOpenNotification = onOpenNotification
        self.onShowInbox = onShowInbox

        guard isBundledApp else { return }
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        refreshCategories(language: language)
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    /// Update quick-action button titles in Notification Center whenever app language changes.
    public func refreshCategories(language: AppLanguage) {
        guard isBundledApp, configuredLanguage != language else { return }
        configuredLanguage = language

        let markRead = UNNotificationAction(
            identifier: Self.markReadActionId,
            title: L10n.t("action.mark_read", language: language),
            options: []
        )
        let markDone = UNNotificationAction(
            identifier: Self.markDoneActionId,
            title: L10n.t("action.mark_done", language: language),
            options: []
        )
        let dismissItem = UNNotificationAction(
            identifier: Self.markDoneActionId,
            title: L10n.t("action.dismiss_item", language: language),
            options: []
        )
        // Never expose destructive `delete_remote` (e.g., Gotify DELETE) as an unguarded banner action.
        let categories: Set<UNNotificationCategory> = [
            UNNotificationCategory(
                identifier: Self.archiveCategoryId,
                actions: [markRead, markDone],
                intentIdentifiers: [],
                options: []
            ),
            UNNotificationCategory(
                identifier: Self.dismissCategoryId,
                actions: [markRead, dismissItem],
                intentIdentifiers: [],
                options: []
            ),
            UNNotificationCategory(
                identifier: Self.readOnlyCategoryId,
                actions: [markRead],
                intentIdentifiers: [],
                options: []
            ),
        ]
        UNUserNotificationCenter.current().setNotificationCategories(categories)
    }

    public func deliverNewNotifications(
        _ notifications: [FfiNotification],
        language: AppLanguage,
        showSystemAlert: Bool,
        playSound: Bool,
        volume: Int,
        doneSemanticsForAccount: (String) -> String? = { _ in nil }
    ) {
        guard !notifications.isEmpty else { return }

        if playSound {
            playAlertSound(volumePercent: volume)
        }
        guard showSystemAlert, isBundledApp else { return }

        let center = UNUserNotificationCenter.current()
        if notifications.count > 1 {
            let content = UNMutableNotificationContent()
            content.title = L10n.t("app.name", language: language)
            content.body = L10n.f("notification.summary_body", language: language, notifications.count)
            content.interruptionLevel = .active
            let req = UNNotificationRequest(
                identifier: Self.summaryIdentifier,
                content: content,
                trigger: nil
            )
            center.add(req)
            publishedIds.insert(Self.summaryIdentifier)
            return
        }

        let n = notifications[0]
        let content = UNMutableNotificationContent()
        content.title = n.repoFullName
        let reasonText = L10n.reasonTitle(n.reason, language: language)
        content.subtitle = n.actorLogin.map { "\(reasonText) · @\($0)" } ?? reasonText
        if let ident = n.identifier, !n.title.contains(ident) {
            content.body = "\(n.title) (\(ident))"
        } else {
            content.body = n.title
        }
        switch doneSemanticsForAccount(n.accountId) {
        case "archive_inbox":
            content.categoryIdentifier = Self.archiveCategoryId
        case "local_dismiss":
            content.categoryIdentifier = Self.dismissCategoryId
        default:
            // Both `none` and destructive `delete_remote` intentionally restrict banner actions to safe Mark as Read.
            content.categoryIdentifier = Self.readOnlyCategoryId
        }
        // Honor Apple HIG (`managing-notifications.md`): standard `.active` interruption level.
        content.interruptionLevel = .active
        content.userInfo = [
            "accountId": n.accountId,
            "notificationId": n.id,
        ]
        let req = UNNotificationRequest(
            identifier: n.compositeKey,
            content: content,
            trigger: nil
        )
        center.add(req)
        publishedIds.insert(n.compositeKey)
    }

    public func sendTestNotification(language: AppLanguage, playSound: Bool, volume: Int) {
        if playSound {
            playAlertSound(volumePercent: volume)
        }
        guard isBundledApp else { return }
        let content = UNMutableNotificationContent()
        content.title = L10n.t("notification.test_title", language: language)
        content.body = L10n.t("notification.test_body", language: language)
        content.interruptionLevel = .active
        let req = UNNotificationRequest(
            identifier: "forgecue.test.\(UUID().uuidString)",
            content: content,
            trigger: nil
        )
        UNUserNotificationCenter.current().add(req)
    }

    public func removeCleared(compositeKeys: [String], hasRemainingUnread: Bool) {
        guard isBundledApp, !publishedIds.isEmpty else { return }
        var toRemove = compositeKeys.filter { publishedIds.contains($0) }
        if !hasRemainingUnread && publishedIds.contains(Self.summaryIdentifier) {
            toRemove.append(Self.summaryIdentifier)
        }
        guard !toRemove.isEmpty else { return }
        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: toRemove)
        for id in toRemove {
            publishedIds.remove(id)
        }
    }

    public func removeAll() {
        guard isBundledApp else { return }
        UNUserNotificationCenter.current().removeAllDeliveredNotifications()
        publishedIds.removeAll()
    }

    public func playAlertSound(volumePercent: Int) {
        let clamped = max(0, min(100, volumePercent))
        guard clamped > 0 else { return }
        // Copy shared system sound before mutating volume to avoid affecting global instances
        guard let template = NSSound(named: NSSound.Name("Glass")) ?? NSSound(named: NSSound.Name("Pop")),
              let sound = template.copy() as? NSSound
        else { return }
        sound.volume = Float(clamped) / 100.0
        sound.play()
    }

    /// Allow banners to present even when ForgeCue's Inbox or Settings window is frontmost
    /// (critical for "Test Notification" and live alerts while triaging).
    nonisolated public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        [.banner, .list]
    }

    nonisolated public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse
    ) async {
        let info = response.notification.request.content.userInfo
        let accountId = info["accountId"] as? String
        let notificationId = info["notificationId"] as? String
        let actionId = response.actionIdentifier

        await MainActor.run { [weak self] in
            guard let self else { return }
            if actionId == Self.markReadActionId, let aid = accountId, let nid = notificationId {
                Task { await self.onMarkAsRead?(aid, nid) }
            } else if actionId == Self.markDoneActionId, let aid = accountId, let nid = notificationId {
                Task { await self.onMarkAsDone?(aid, nid) }
            } else if let aid = accountId, let nid = notificationId {
                Task { await self.onOpenNotification?(aid, nid) }
            } else {
                self.onShowInbox?()
            }
        }
    }
}
