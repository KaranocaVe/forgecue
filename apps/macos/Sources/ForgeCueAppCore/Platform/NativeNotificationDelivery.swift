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
    public let interruptionLevel: UNNotificationInterruptionLevel
    public let playSystemSound: Bool
    public let userInfo: [String: String]

    public init(
        identifier: String,
        title: String,
        subtitle: String?,
        body: String,
        threadIdentifier: String?,
        categoryIdentifier: String?,
        interruptionLevel: UNNotificationInterruptionLevel = .active,
        playSystemSound: Bool,
        userInfo: [String: String]
    ) {
        self.identifier = identifier
        self.title = title
        self.subtitle = subtitle
        self.body = body
        self.threadIdentifier = threadIdentifier
        self.categoryIdentifier = categoryIdentifier
        self.interruptionLevel = interruptionLevel
        self.playSystemSound = playSystemSound
        self.userInfo = userInfo
    }
}

/// Pure delivery and withdrawal decision produced via Rust Core's `ffiPlanNotificationDelivery`.
///
/// All alert audio routes strictly through `UNUserNotificationCenter` (`content.sound = .default`)
/// so macOS Focus / Do Not Disturb, Sound settings, and notification authorization are always respected.
public struct NotificationDeliveryPlan: Equatable, Sendable {
    public let requests: [PlannedNotificationRequest]
    public let withdrawIds: [String]
    public let nextActiveBatchKeys: [String]

    public init(
        requests: [PlannedNotificationRequest],
        withdrawIds: [String] = [],
        nextActiveBatchKeys: [String] = []
    ) {
        self.requests = requests
        self.withdrawIds = withdrawIds
        self.nextActiveBatchKeys = nextActiveBatchKeys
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

/// Native macOS `UserNotifications` delivery, Dock badging, per-key batch withdrawal tracking,
/// and quick-action handler backed by Rust Core's `ffiPlanNotificationDelivery`.
/// Safely no-ops in headless `swift test` runs without a bundled `.app` identifier.
@MainActor
public final class NativeNotificationDelivery: NSObject, UNUserNotificationCenterDelegate {
    public nonisolated static let archiveCategoryId = "FORGECUE_NOTIF_ARCHIVE"
    public nonisolated static let dismissCategoryId = "FORGECUE_NOTIF_DISMISS"
    public nonisolated static let readOnlyCategoryId = "FORGECUE_NOTIF_READ_ONLY"
    public nonisolated static let markReadActionId = "FORGECUE_MARK_AS_READ"
    public nonisolated static let markDoneActionId = "FORGECUE_MARK_AS_DONE"
    public nonisolated static let summaryIdentifier = "forgecue-batch"
    public nonisolated static let testIdentifierPrefix = "forgecue.test."
    public nonisolated static let individualDeliveryLimit = 3

    private var onMarkAsRead: (@MainActor @Sendable (String, String) async -> Void)?
    private var onMarkAsDone: (@MainActor @Sendable (String, String) async -> Void)?
    private var onOpenNotification: (@MainActor @Sendable (String, String) async -> Void)?
    private var onShowInbox: (@MainActor @Sendable () -> Void)?
    private var shouldSuppressForegroundBanners: (@MainActor @Sendable () -> Bool)?
    private var configuredLanguage: AppLanguage?

    /// Tracked composite keys currently represented by an active coalesced summary banner
    /// so partial clears withdraw only individual keys and full clears withdraw the summary banner.
    public private(set) var activeBatchKeys: [String] = []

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
        onShowInbox: @escaping @MainActor @Sendable () -> Void,
        shouldSuppressForegroundBanners: (@MainActor @Sendable () -> Bool)? = nil
    ) {
        self.onMarkAsRead = onMarkAsRead
        self.onMarkAsDone = onMarkAsDone
        self.onOpenNotification = onOpenNotification
        self.onShowInbox = onShowInbox
        if let shouldSuppressForegroundBanners {
            self.shouldSuppressForegroundBanners = shouldSuppressForegroundBanners
        }
    }

    /// Installs callbacks and queries current system authorization WITHOUT prompting at launch
    /// (`privacy.md › Requesting permission`, `onboarding.md › Additional requests`).
    @discardableResult
    public func configure(
        language: AppLanguage,
        onMarkAsRead: @escaping @MainActor @Sendable (String, String) async -> Void,
        onMarkAsDone: @escaping @MainActor @Sendable (String, String) async -> Void,
        onOpenNotification: @escaping @MainActor @Sendable (String, String) async -> Void,
        onShowInbox: @escaping @MainActor @Sendable () -> Void,
        shouldSuppressForegroundBanners: (@MainActor @Sendable () -> Bool)? = nil
    ) async -> OSNotificationAuthorizationStatus {
        installCallbacks(
            onMarkAsRead: onMarkAsRead,
            onMarkAsDone: onMarkAsDone,
            onOpenNotification: onOpenNotification,
            onShowInbox: onShowInbox,
            shouldSuppressForegroundBanners: shouldSuppressForegroundBanners
        )

        guard isBundledApp else { return .unbundled }
        installDelegateIfBundled(language: language)
        return await currentAuthorizationStatus()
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

    /// Keeps macOS Dock badge synchronized with unread count (`notifications.md › Badging`).
    public func syncBadgeCount(_ count: Int) {
        guard isBundledApp else { return }
        let clamped = max(0, count)
        Task.detached(priority: .utility) {
            let settings = await UNUserNotificationCenter.current().notificationSettings()
            guard settings.authorizationStatus == .authorized || settings.authorizationStatus == .provisional else {
                return
            }
            if settings.badgeSetting == .enabled {
                try? await UNUserNotificationCenter.current().setBadgeCount(clamped)
            } else {
                try? await UNUserNotificationCenter.current().setBadgeCount(0)
            }
        }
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

    /// Pure delivery planner delegating burst coalescing (`<= 3` individual vs summary batch) and
    /// active-batch withdrawal tracking directly to Rust Core (`ffiPlanNotificationDelivery`).
    public nonisolated static func buildDeliveryPlan(
        notifications: [FfiNotification],
        activeBatchKeys: [String] = [],
        removedKeys: [String] = [],
        hasRemainingUnread: Bool = true,
        language: AppLanguage,
        showSystemAlert: Bool,
        playSound: Bool,
        capabilitiesForAccount: ((String) -> FfiCapabilities?)? = nil
    ) -> NotificationDeliveryPlan {
        guard showSystemAlert else {
            let withdrawOnly = ffiPlanNotificationDelivery(
                newItems: [],
                activeBatchKeys: activeBatchKeys,
                removedKeys: removedKeys,
                hasRemainingUnread: hasRemainingUnread
            )
            return NotificationDeliveryPlan(
                requests: [],
                withdrawIds: withdrawOnly.withdrawIds,
                nextActiveBatchKeys: withdrawOnly.nextActiveBatchKeys
            )
        }

        let newKeys = notifications.map {
            FfiNotificationKey(accountId: $0.accountId, notificationId: $0.id)
        }
        let corePlan = ffiPlanNotificationDelivery(
            newItems: newKeys,
            activeBatchKeys: activeBatchKeys,
            removedKeys: removedKeys,
            hasRemainingUnread: hasRemainingUnread
        )

        var byKey: [String: FfiNotification] = [:]
        byKey.reserveCapacity(notifications.count)
        for n in notifications where byKey[n.compositeKey] == nil {
            byKey[n.compositeKey] = n
        }

        if !corePlan.individualKeys.isEmpty {
            let selected = corePlan.individualKeys.compactMap { byKey[$0] }
            let firstActiveIndex = selected.firstIndex { $0.urgency.lowercased() != "low" }
            let requests = selected.enumerated().map { index, n -> PlannedNotificationRequest in
                let reasonText = L10n.reasonTitle(n.reason, language: language)
                let actorDisplay = n.displayActorLabel
                    .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                    .flatMap { $0.isEmpty ? nil : $0 }
                let subtitle = actorDisplay.map { "\(reasonText) · \($0)" } ?? reasonText
                let body: String
                if let ident = n.identifier, !ident.isEmpty, !n.title.contains(ident) {
                    body = "\(n.title) (\(ident))"
                } else {
                    body = n.title
                }
                let categoryId: String
                if let lookup = capabilitiesForAccount {
                    if let caps = lookup(n.accountId), caps.isSafeForAutoDone {
                        categoryId = caps.doneSemantics == "local_dismiss"
                            ? Self.dismissCategoryId
                            : Self.archiveCategoryId
                    } else {
                        // Providers with `isSafeForAutoDone == false` (including destructive `delete_remote`
                        // and `none`) intentionally restrict banner actions to safe Mark as Read.
                        categoryId = Self.readOnlyCategoryId
                    }
                } else if n.eligibility.canMarkDone && n.eligibility.isSafeForAutoDone {
                    categoryId = n.eligibility.doneSemantics == "local_dismiss"
                        ? Self.dismissCategoryId
                        : Self.archiveCategoryId
                } else {
                    categoryId = Self.readOnlyCategoryId
                }
                let displayContainer = PresentationMapping.displayContainerName(for: n)
                let interruptionLevel: UNNotificationInterruptionLevel =
                    (n.urgency.lowercased() == "low") ? .passive : .active
                return PlannedNotificationRequest(
                    identifier: n.compositeKey,
                    title: displayContainer,
                    subtitle: subtitle,
                    body: body,
                    threadIdentifier: "\(n.accountId):\(n.repoFullName)",
                    categoryIdentifier: categoryId,
                    interruptionLevel: interruptionLevel,
                    playSystemSound: playSound && firstActiveIndex == index,
                    userInfo: [
                        "accountId": n.accountId,
                        "notificationId": n.id,
                    ]
                )
            }
            return NotificationDeliveryPlan(
                requests: requests,
                withdrawIds: corePlan.withdrawIds,
                nextActiveBatchKeys: corePlan.nextActiveBatchKeys
            )
        }

        if let batch = corePlan.summary {
            let batchItems = batch.compositeKeys.compactMap { byKey[$0] }
            let previewTitles = batchItems.prefix(3).compactMap { n -> String? in
                let trimmed = n.title.trimmingCharacters(in: .whitespacesAndNewlines)
                return trimmed.isEmpty ? nil : trimmed
            }

            let count = Int(batch.count)
            let body: String
            if previewTitles.isEmpty {
                body = L10n.plural("notification.summary_body", count: count, language: language)
            } else {
                // Append ellipsis when additional batch items extend beyond the preview titles (`notifications.md › Content`).
                let joined = previewTitles.joined(separator: " · ")
                let preview = count > previewTitles.count ? "\(joined)…" : joined
                body = L10n.f("notification.summary_body_preview", language: language, count, preview)
            }

            let allLowUrgency = !batchItems.isEmpty && batchItems.allSatisfy { $0.urgency.lowercased() == "low" }
            let batchInterruption: UNNotificationInterruptionLevel = allLowUrgency ? .passive : .active

            let summary = PlannedNotificationRequest(
                identifier: batch.notificationId,
                title: L10n.t("notification.summary_title", language: language),
                subtitle: nil,
                body: body,
                threadIdentifier: nil,
                categoryIdentifier: nil,
                interruptionLevel: batchInterruption,
                playSystemSound: playSound && batchInterruption != .passive,
                userInfo: [:]
            )
            return NotificationDeliveryPlan(
                requests: [summary],
                withdrawIds: corePlan.withdrawIds,
                nextActiveBatchKeys: corePlan.nextActiveBatchKeys
            )
        }

        return NotificationDeliveryPlan(
            requests: [],
            withdrawIds: corePlan.withdrawIds,
            nextActiveBatchKeys: corePlan.nextActiveBatchKeys
        )
    }

    /// Pure withdrawal planner delegating per-key active-batch tracking and zero-unread summary
    /// withdrawal directly to Rust Core (`ffiPlanNotificationDelivery`).
    public nonisolated static func planRemoval(
        compositeKeys: [String],
        activeBatchKeys: [String],
        hasRemainingUnread: Bool
    ) -> (withdrawIds: [String], nextActiveBatchKeys: [String]) {
        let corePlan = ffiPlanNotificationDelivery(
            newItems: [],
            activeBatchKeys: activeBatchKeys,
            removedKeys: compositeKeys,
            hasRemainingUnread: hasRemainingUnread
        )
        return (corePlan.withdrawIds, corePlan.nextActiveBatchKeys)
    }

    /// Pure foreground presentation policy (`notifications.md › Best practices`).
    public nonisolated static func foregroundPresentationOptions(
        identifier: String,
        hasSound: Bool,
        isViewingInbox: Bool
    ) -> UNNotificationPresentationOptions {
        if identifier.hasPrefix(Self.testIdentifierPrefix) {
            return hasSound ? [.banner, .list, .sound] : [.banner, .list]
        }
        if isViewingInbox {
            return []
        }
        return hasSound ? [.banner, .list, .sound] : [.banner, .list]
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

    /// Update quick-action button titles, SF Symbol icons, and privacy placeholders in Notification Center
    /// whenever app language changes (`notifications.md › Content`, `notifications.md › Notification actions`).
    public func refreshCategories(language: AppLanguage) {
        guard isBundledApp, configuredLanguage != language else { return }
        configuredLanguage = language

        let markRead = UNNotificationAction(
            identifier: Self.markReadActionId,
            title: L10n.t("action.mark_read", language: language),
            options: [],
            icon: UNNotificationActionIcon(systemImageName: "envelope.open")
        )
        let markDone = UNNotificationAction(
            identifier: Self.markDoneActionId,
            title: L10n.t("action.mark_done", language: language),
            options: [],
            icon: UNNotificationActionIcon(systemImageName: "checkmark")
        )
        let dismissItem = UNNotificationAction(
            identifier: Self.markDoneActionId,
            title: L10n.t("action.dismiss_item", language: language),
            options: [],
            icon: UNNotificationActionIcon(systemImageName: "checkmark.circle")
        )
        let hiddenPlaceholder = L10n.t("notification.hidden_preview_placeholder", language: language)

        // Never expose destructive `delete_remote` (e.g., Gotify DELETE) as an unguarded banner action.
        let categories: Set<UNNotificationCategory> = [
            UNNotificationCategory(
                identifier: Self.archiveCategoryId,
                actions: [markRead, markDone],
                intentIdentifiers: [],
                hiddenPreviewsBodyPlaceholder: hiddenPlaceholder,
                options: []
            ),
            UNNotificationCategory(
                identifier: Self.dismissCategoryId,
                actions: [markRead, dismissItem],
                intentIdentifiers: [],
                hiddenPreviewsBodyPlaceholder: hiddenPlaceholder,
                options: []
            ),
            UNNotificationCategory(
                identifier: Self.readOnlyCategoryId,
                actions: [markRead],
                intentIdentifiers: [],
                hiddenPreviewsBodyPlaceholder: hiddenPlaceholder,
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
        hasRemainingUnread: Bool = true,
        capabilitiesForAccount: ((String) -> FfiCapabilities?)? = nil
    ) {
        let plan = Self.buildDeliveryPlan(
            notifications: notifications,
            activeBatchKeys: activeBatchKeys,
            removedKeys: [],
            hasRemainingUnread: hasRemainingUnread,
            language: language,
            showSystemAlert: showSystemAlert,
            playSound: playSound,
            capabilitiesForAccount: capabilitiesForAccount
        )
        activeBatchKeys = plan.nextActiveBatchKeys

        guard isBundledApp else { return }
        if !plan.withdrawIds.isEmpty {
            UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: plan.withdrawIds)
        }
        guard !plan.requests.isEmpty else { return }
        let requests = plan.requests
        Task.detached(priority: .utility) {
            for planned in requests {
                try? await Self.enqueueSystemRequest(planned)
            }
        }
    }

    public func sendTestNotification(
        language: AppLanguage,
        playSound: Bool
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
            identifier: "\(Self.testIdentifierPrefix)\(UUID().uuidString)",
            title: L10n.t("notification.test_title", language: language),
            subtitle: nil,
            body: L10n.t("notification.test_body", language: language),
            threadIdentifier: nil,
            categoryIdentifier: nil,
            playSystemSound: playSound,
            userInfo: [:]
        )

        do {
            try await Self.enqueueSystemRequest(planned)
            return (status, .delivered)
        } catch {
            return (status, .failed(error.localizedDescription))
        }
    }

    /// Withdraw cleared notification identifiers and (when every batch key is cleared or no unread
    /// items remain) any coalesced summary banner using Rust Core's active-batch withdrawal tracker.
    public func removeCleared(compositeKeys: [String], hasRemainingUnread: Bool) {
        let planned = Self.planRemoval(
            compositeKeys: compositeKeys,
            activeBatchKeys: activeBatchKeys,
            hasRemainingUnread: hasRemainingUnread
        )
        activeBatchKeys = planned.nextActiveBatchKeys

        guard isBundledApp, !planned.withdrawIds.isEmpty else { return }
        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: planned.withdrawIds)
    }

    public func removeAll() {
        activeBatchKeys = []
        guard isBundledApp else { return }
        UNUserNotificationCenter.current().removeAllDeliveredNotifications()
        syncBadgeCount(0)
    }

    /// Suppress intrusive live banners while the user is actively viewing the Inbox, while always
    /// showing explicit user-initiated Test Notifications (`notifications.md › Best practices`).
    nonisolated public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        let identifier = notification.request.identifier
        let hasSound = notification.request.content.sound != nil
        let isViewingInbox = await MainActor.run {
            self.shouldSuppressForegroundBanners?() ?? false
        }
        return Self.foregroundPresentationOptions(
            identifier: identifier,
            hasSound: hasSound,
            isViewingInbox: isViewingInbox
        )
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
        content.interruptionLevel = planned.interruptionLevel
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
