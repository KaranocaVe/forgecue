import AppKit
import ForgeCueFFI
import Foundation
import UserNotifications

/// Live macOS system notification permission & presentation state for ForgeCue.
public enum OSNotificationAuthorizationStatus: Equatable, Sendable {
    /// Process is not running from a `.app` bundle (e.g. headless `swift test` or CLI binary).
    case unbundled
    /// User has not yet been prompted for macOS notification authorization.
    case notDetermined
    /// Authorized and banners/alerts or Notification Center presentation is enabled.
    case authorized
    /// Authorized/provisional, but alert banners are turned off in macOS System Settings.
    case bannersDisabled
    /// Explicitly denied in macOS System Settings.
    case denied
}

/// Pure, unit-testable representation of a single `UNNotificationRequest` to schedule.
public struct PlannedNotificationRequest: Equatable, Sendable {
    public let identifier: String
    public let title: String
    public let subtitle: String?
    public let body: String
    public let threadIdentifier: String?
    public let categoryIdentifier: String?
    public let playSystemSound: Bool
    public let userInfo: [String: String]

    public init(
        identifier: String,
        title: String,
        subtitle: String?,
        body: String,
        threadIdentifier: String?,
        categoryIdentifier: String?,
        playSystemSound: Bool,
        userInfo: [String: String]
    ) {
        self.identifier = identifier
        self.title = title
        self.subtitle = subtitle
        self.body = body
        self.threadIdentifier = threadIdentifier
        self.categoryIdentifier = categoryIdentifier
        self.playSystemSound = playSystemSound
        self.userInfo = userInfo
    }
}

/// Pure delivery decision for a batch of newly arrived notifications.
public struct NotificationDeliveryPlan: Equatable, Sendable {
    public let requests: [PlannedNotificationRequest]
    /// Non-nil ONLY in explicit sound-only mode (`showSystemAlert == false && playSound && volume > 0`).
    public let playFallbackSoundVolume: Int?

    public init(requests: [PlannedNotificationRequest], playFallbackSoundVolume: Int?) {
        self.requests = requests
        self.playFallbackSoundVolume = playFallbackSoundVolume
    }
}

/// Pure action routing decision for `UNUserNotificationCenterDelegate.didReceive(_:)`.
public enum NotificationResponseAction: Equatable, Sendable {
    case ignore
    case markAsRead(accountId: String, notificationId: String)
    case markAsDone(accountId: String, notificationId: String)
    case openNotification(accountId: String, notificationId: String)
    case showInbox
}

/// Result of attempting to deliver a user-triggered test notification.
public enum TestNotificationOutcome: Equatable, Sendable {
    case delivered
    case blocked(OSNotificationAuthorizationStatus)
    case failed(String)
}

/// Native macOS `UserNotifications` delivery and quick-action handler.
/// Safely no-ops in headless `swift test` runs without a bundled `.app` identifier.
@MainActor
public final class NativeNotificationDelivery: NSObject, UNUserNotificationCenterDelegate {
    public nonisolated static let archiveCategoryId = "FORGECUE_NOTIF_ARCHIVE"
    public nonisolated static let dismissCategoryId = "FORGECUE_NOTIF_DISMISS"
    public nonisolated static let readOnlyCategoryId = "FORGECUE_NOTIF_READ_ONLY"
    public nonisolated static let markReadActionId = "FORGECUE_MARK_AS_READ"
    public nonisolated static let markDoneActionId = "FORGECUE_MARK_AS_DONE"
    public nonisolated static let summaryIdentifier = "forgecue.summary"
    public nonisolated static let individualDeliveryLimit = 3

    private var onMarkAsRead: (@MainActor @Sendable (String, String) async -> Void)?
    private var onMarkAsDone: (@MainActor @Sendable (String, String) async -> Void)?
    private var onOpenNotification: (@MainActor @Sendable (String, String) async -> Void)?
    private var onShowInbox: (@MainActor @Sendable () -> Void)?
    private var configuredLanguage: AppLanguage?

    public var isBundledApp: Bool {
        Bundle.main.bundleURL.pathExtension == "app" && Bundle.main.bundleIdentifier != nil
    }

    /// Synchronously register the `UNUserNotificationCenter` delegate and categories during
    /// `applicationDidFinishLaunching` BEFORE any `await` so macOS never drops cold-launch
    /// notification clicks or quick-action responses.
    public func installDelegateIfBundled(language: AppLanguage) {
        guard isBundledApp else { return }
        UNUserNotificationCenter.current().delegate = self
        refreshCategories(language: language)
    }

    public func installCallbacks(
        onMarkAsRead: @escaping @MainActor @Sendable (String, String) async -> Void,
        onMarkAsDone: @escaping @MainActor @Sendable (String, String) async -> Void,
        onOpenNotification: @escaping @MainActor @Sendable (String, String) async -> Void,
        onShowInbox: @escaping @MainActor @Sendable () -> Void
    ) {
        self.onMarkAsRead = onMarkAsRead
        self.onMarkAsDone = onMarkAsDone
        self.onOpenNotification = onOpenNotification
        self.onShowInbox = onShowInbox
    }

    @discardableResult
    public func configure(
        language: AppLanguage,
        showNotifications: Bool,
        onMarkAsRead: @escaping @MainActor @Sendable (String, String) async -> Void,
        onMarkAsDone: @escaping @MainActor @Sendable (String, String) async -> Void,
        onOpenNotification: @escaping @MainActor @Sendable (String, String) async -> Void,
        onShowInbox: @escaping @MainActor @Sendable () -> Void
    ) async -> OSNotificationAuthorizationStatus {
        installCallbacks(
            onMarkAsRead: onMarkAsRead,
            onMarkAsDone: onMarkAsDone,
            onOpenNotification: onOpenNotification,
            onShowInbox: onShowInbox
        )

        guard isBundledApp else { return .unbundled }
        installDelegateIfBundled(language: language)

        let status = await currentAuthorizationStatus()
        if showNotifications && status == .notDetermined {
            return await requestAuthorization()
        }
        return status
    }

    public func currentAuthorizationStatus() async -> OSNotificationAuthorizationStatus {
        guard isBundledApp else { return .unbundled }
        return await Self.fetchAuthorizationStatusFromSystem()
    }

    @discardableResult
    public func requestAuthorization() async -> OSNotificationAuthorizationStatus {
        guard isBundledApp else { return .unbundled }
        _ = try? await Self.requestSystemAuthorization()
        return await Self.fetchAuthorizationStatusFromSystem()
    }

    /// Deep-link straight to ForgeCue's entry in System Settings → Notifications.
    public static func openSystemNotificationSettings() {
        let bundleId = Bundle.main.bundleIdentifier ?? "io.forgecue.app"
        let specific = URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=\(bundleId)")
        let fallback = URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension")
        if let specific, NSWorkspace.shared.open(specific) {
            return
        }
        if let fallback {
            NSWorkspace.shared.open(fallback)
        }
    }

    /// Pure classification of macOS `UNNotificationSettings` values for deterministic unit testing.
    public nonisolated static func classifyAuthorizationStatus(
        authorizationStatus: UNAuthorizationStatus,
        alertStyle: UNAlertStyle,
        alertSetting: UNNotificationSetting,
        notificationCenterSetting: UNNotificationSetting
    ) -> OSNotificationAuthorizationStatus {
        switch authorizationStatus {
        case .notDetermined:
            return .notDetermined
        case .denied:
            return .denied
        case .authorized, .provisional:
            if alertStyle == .none || alertSetting == .disabled {
                return .bannersDisabled
            }
            return .authorized
        @unknown default:
            return .authorized
        }
    }

    /// Pure delivery planner for incoming notification batches (unit-tested without `UNUserNotificationCenter`).
    public nonisolated static func buildDeliveryPlan(
        notifications: [FfiNotification],
        language: AppLanguage,
        showSystemAlert: Bool,
        playSound: Bool,
        volume: Int,
        doneSemanticsForAccount: (String) -> String? = { _ in nil }
    ) -> NotificationDeliveryPlan {
        guard !notifications.isEmpty else {
            return NotificationDeliveryPlan(requests: [], playFallbackSoundVolume: nil)
        }

        let clampedVolume = max(0, min(100, volume))
        let shouldPlaySound = playSound && clampedVolume > 0

        if !showSystemAlert {
            return NotificationDeliveryPlan(
                requests: [],
                playFallbackSoundVolume: shouldPlaySound ? clampedVolume : nil
            )
        }

        if notifications.count <= Self.individualDeliveryLimit {
            let requests = notifications.enumerated().map { index, n -> PlannedNotificationRequest in
                let reasonText = L10n.reasonTitle(n.reason, language: language)
                let subtitle = n.actorLogin.map { "\(reasonText) · @\($0)" } ?? reasonText
                let body: String
                if let ident = n.identifier, !n.title.contains(ident) {
                    body = "\(n.title) (\(ident))"
                } else {
                    body = n.title
                }
                let categoryId: String
                switch doneSemanticsForAccount(n.accountId) {
                case "archive_inbox":
                    categoryId = Self.archiveCategoryId
                case "local_dismiss":
                    categoryId = Self.dismissCategoryId
                default:
                    // Both `none` and destructive `delete_remote` intentionally restrict banner actions to safe Mark as Read.
                    categoryId = Self.readOnlyCategoryId
                }
                return PlannedNotificationRequest(
                    identifier: n.compositeKey,
                    title: n.repoFullName,
                    subtitle: subtitle,
                    body: body,
                    threadIdentifier: n.repoFullName,
                    categoryIdentifier: categoryId,
                    playSystemSound: shouldPlaySound && index == 0,
                    userInfo: [
                        "accountId": n.accountId,
                        "notificationId": n.id,
                    ]
                )
            }
            return NotificationDeliveryPlan(requests: requests, playFallbackSoundVolume: nil)
        }

        let previewTitles = notifications.prefix(3).compactMap { n -> String? in
            let trimmed = n.title.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return nil }
            if trimmed.count > 44 {
                return String(trimmed.prefix(43)) + "…"
            }
            return trimmed
        }

        let body: String
        if previewTitles.isEmpty {
            body = L10n.plural("notification.summary_body", count: notifications.count, language: language)
        } else {
            let preview = previewTitles.joined(separator: " · ") + " · …"
            body = L10n.f("notification.summary_body_preview", language: language, notifications.count, preview)
        }

        let summary = PlannedNotificationRequest(
            identifier: Self.summaryIdentifier,
            title: L10n.t("app.name", language: language),
            subtitle: nil,
            body: body,
            threadIdentifier: nil,
            categoryIdentifier: nil,
            playSystemSound: shouldPlaySound,
            userInfo: [:]
        )
        return NotificationDeliveryPlan(requests: [summary], playFallbackSoundVolume: nil)
    }

    /// Pure routing decision for `UNUserNotificationCenterDelegate.didReceive(_:)`.
    public nonisolated static func resolveResponseAction(
        actionIdentifier: String,
        accountId: String?,
        notificationId: String?
    ) -> NotificationResponseAction {
        if actionIdentifier == UNNotificationDismissActionIdentifier {
            return .ignore
        }
        switch actionIdentifier {
        case Self.markReadActionId:
            if let aid = accountId, let nid = notificationId {
                return .markAsRead(accountId: aid, notificationId: nid)
            }
            return .ignore
        case Self.markDoneActionId:
            if let aid = accountId, let nid = notificationId {
                return .markAsDone(accountId: aid, notificationId: nid)
            }
            return .ignore
        case UNNotificationDefaultActionIdentifier:
            if let aid = accountId, let nid = notificationId {
                return .openNotification(accountId: aid, notificationId: nid)
            }
            return .showInbox
        default:
            return .ignore
        }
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
        let plan = Self.buildDeliveryPlan(
            notifications: notifications,
            language: language,
            showSystemAlert: showSystemAlert,
            playSound: playSound,
            volume: volume,
            doneSemanticsForAccount: doneSemanticsForAccount
        )

        if let fallbackVolume = plan.playFallbackSoundVolume {
            playAlertSound(volumePercent: fallbackVolume)
            return
        }

        guard isBundledApp, !plan.requests.isEmpty else { return }
        let requests = plan.requests
        Task.detached(priority: .utility) {
            for planned in requests {
                try? await Self.enqueueSystemRequest(planned)
            }
        }
    }

    public func sendTestNotification(
        language: AppLanguage,
        playSound: Bool,
        volume: Int
    ) async -> (status: OSNotificationAuthorizationStatus, outcome: TestNotificationOutcome) {
        guard isBundledApp else {
            return (.unbundled, .blocked(.unbundled))
        }

        var status = await currentAuthorizationStatus()
        if status == .notDetermined {
            status = await requestAuthorization()
        }

        guard status == .authorized else {
            return (status, .blocked(status))
        }

        let planned = PlannedNotificationRequest(
            identifier: "forgecue.test.\(UUID().uuidString)",
            title: L10n.t("notification.test_title", language: language),
            subtitle: nil,
            body: L10n.t("notification.test_body", language: language),
            threadIdentifier: nil,
            categoryIdentifier: nil,
            playSystemSound: playSound && volume > 0,
            userInfo: [:]
        )

        do {
            try await Self.enqueueSystemRequest(planned)
            return (status, .delivered)
        } catch {
            return (status, .failed(error.localizedDescription))
        }
    }

    /// Directly remove cleared notification identifiers from Notification Center without
    /// relying on an in-memory session set so banners delivered prior to an app restart also clear.
    public func removeCleared(compositeKeys: [String], hasRemainingUnread: Bool) {
        guard isBundledApp else { return }
        var toRemove = compositeKeys
        if !hasRemainingUnread {
            toRemove.append(Self.summaryIdentifier)
        }
        guard !toRemove.isEmpty else { return }
        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: toRemove)
    }

    public func removeAll() {
        guard isBundledApp else { return }
        UNUserNotificationCenter.current().removeAllDeliveredNotifications()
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

    /// Allow banners (and attached Focus-compliant sound) to present even when ForgeCue's
    /// Inbox or Settings window is frontmost (critical for "Test Notification" and live alerts).
    nonisolated public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        notification.request.content.sound != nil ? [.banner, .list, .sound] : [.banner, .list]
    }

    nonisolated public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse
    ) async {
        let info = response.notification.request.content.userInfo
        let accountId = info["accountId"] as? String
        let notificationId = info["notificationId"] as? String
        let action = Self.resolveResponseAction(
            actionIdentifier: response.actionIdentifier,
            accountId: accountId,
            notificationId: notificationId
        )
        guard action != .ignore else { return }
        await handleResolvedResponse(action)
    }

    private func handleResolvedResponse(_ action: NotificationResponseAction) async {
        switch action {
        case .ignore:
            return
        case .markAsRead(let aid, let nid):
            await onMarkAsRead?(aid, nid)
        case .markAsDone(let aid, let nid):
            await onMarkAsDone?(aid, nid)
        case .openNotification(let aid, let nid):
            await onOpenNotification?(aid, nid)
        case .showInbox:
            onShowInbox?()
        }
    }

    // MARK: - Nonisolated UNUserNotificationCenter Bridge (Swift 6 Strict Concurrency Safe)

    private nonisolated static func fetchAuthorizationStatusFromSystem() async -> OSNotificationAuthorizationStatus {
        let settings = await UNUserNotificationCenter.current().notificationSettings()
        return classifyAuthorizationStatus(
            authorizationStatus: settings.authorizationStatus,
            alertStyle: settings.alertStyle,
            alertSetting: settings.alertSetting,
            notificationCenterSetting: settings.notificationCenterSetting
        )
    }

    private nonisolated static func requestSystemAuthorization() async throws -> Bool {
        try await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge])
    }

    private nonisolated static func enqueueSystemRequest(_ planned: PlannedNotificationRequest) async throws {
        let content = UNMutableNotificationContent()
        content.title = planned.title
        if let subtitle = planned.subtitle {
            content.subtitle = subtitle
        }
        content.body = planned.body
        if let threadId = planned.threadIdentifier {
            content.threadIdentifier = threadId
        }
        if let categoryId = planned.categoryIdentifier {
            content.categoryIdentifier = categoryId
        }
        // Honor Apple HIG (`managing-notifications.md`): standard `.active` interruption level.
        content.interruptionLevel = .active
        if planned.playSystemSound {
            content.sound = .default
        }
        if !planned.userInfo.isEmpty {
            content.userInfo = planned.userInfo
        }
        let req = UNNotificationRequest(
            identifier: planned.identifier,
            content: content,
            trigger: nil
        )
        try await UNUserNotificationCenter.current().add(req)
    }
}
