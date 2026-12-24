import AppKit
import Carbon
import ForgeCueFFI
import Foundation
import Network
import ServiceManagement
import UserNotifications

/// Native macOS `UserNotifications` delivery and quick-action handler.
/// Safely no-ops in headless `swift test` runs without a bundled `.app` identifier.
@MainActor
public final class NativeNotificationDelivery: NSObject, UNUserNotificationCenterDelegate {
    private static let categoryId = "FORGECUE_NOTIFICATION"
    private static let markReadActionId = "FORGECUE_MARK_AS_READ"
    private static let markDoneActionId = "FORGECUE_MARK_AS_DONE"
    private static let summaryIdentifier = "forgecue.summary"

    private var onMarkAsRead: ((String, String) -> Void)?
    private var onMarkAsDone: ((String, String) -> Void)?
    private var onOpenNotification: ((String, String) -> Void)?
    private var onShowInbox: (() -> Void)?
    private var publishedIds: Set<String> = []

    private var isBundledApp: Bool {
        Bundle.main.bundleURL.pathExtension == "app" && Bundle.main.bundleIdentifier != nil
    }

    public func configure(
        language: AppLanguage,
        onMarkAsRead: @escaping (String, String) -> Void,
        onMarkAsDone: @escaping (String, String) -> Void,
        onOpenNotification: @escaping (String, String) -> Void,
        onShowInbox: @escaping () -> Void
    ) {
        self.onMarkAsRead = onMarkAsRead
        self.onMarkAsDone = onMarkAsDone
        self.onOpenNotification = onOpenNotification
        self.onShowInbox = onShowInbox

        guard isBundledApp else { return }
        let center = UNUserNotificationCenter.current()
        center.delegate = self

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
        let category = UNNotificationCategory(
            identifier: Self.categoryId,
            actions: [markRead, markDone],
            intentIdentifiers: [],
            options: []
        )
        center.setNotificationCategories([category])
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    public func deliverNewNotifications(
        _ notifications: [FfiNotification],
        language: AppLanguage,
        showSystemAlert: Bool,
        playSound: Bool,
        volume: Int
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
        content.categoryIdentifier = Self.categoryId
        // Honor Apple HIG (`managing-notifications.md`): standard `.active` interruption level;
        // never abuse `.timeSensitive` for routine inbox traffic.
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
        if let sound = NSSound(named: NSSound.Name("Glass")) ?? NSSound(named: NSSound.Name("Pop")) {
            sound.volume = Float(clamped) / 100.0
            sound.play()
        }
    }

    nonisolated public func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let info = response.notification.request.content.userInfo
        let accountId = info["accountId"] as? String
        let notificationId = info["notificationId"] as? String
        let actionId = response.actionIdentifier

        Task { @MainActor [weak self] in
            guard let self else { return }
            if actionId == Self.markReadActionId, let aid = accountId, let nid = notificationId {
                self.onMarkAsRead?(aid, nid)
            } else if actionId == Self.markDoneActionId, let aid = accountId, let nid = notificationId {
                self.onMarkAsDone?(aid, nid)
            } else if let aid = accountId, let nid = notificationId {
                self.onOpenNotification?(aid, nid)
            } else {
                self.onShowInbox?()
            }
        }
        completionHandler()
    }
}

/// Native macOS Launch at Login controller backed by `ServiceManagement.SMAppService`.
public enum LoginItemController {
    public enum Status: String, Sendable {
        case enabled
        case notRegistered
        case requiresApproval
        case unavailable
    }

    public static func currentStatus() -> Status {
        guard Bundle.main.bundleURL.pathExtension == "app" else {
            return .unavailable
        }
        switch SMAppService.mainApp.status {
        case .enabled: return .enabled
        case .requiresApproval: return .requiresApproval
        case .notRegistered, .notFound: return .notRegistered
        @unknown default: return .unavailable
        }
    }

    public static func setEnabled(_ enabled: Bool) throws {
        guard Bundle.main.bundleURL.pathExtension == "app" else { return }
        if enabled {
            try SMAppService.mainApp.register()
        } else {
            try SMAppService.mainApp.unregister()
        }
    }

    public static func openLoginItemsSystemSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension") {
            NSWorkspace.shared.open(url)
        }
    }
}

/// Inspects Sparkle 2 signing & feed metadata honestly without faking updates in local builds.
public enum UpdateAvailability {
    public enum Status: Equatable, Sendable {
        case sparkleConfigured(feedUrl: String)
        case unsignedLocalBuild
    }

    public static func inspect() -> Status {
        let info = Bundle.main.infoDictionary ?? [:]
        if let feed = info["SUFeedURL"] as? String,
           !feed.isEmpty,
           let key = info["SUPublicEDKey"] as? String,
           !key.isEmpty
        {
            return .sparkleConfigured(feedUrl: feed)
        }
        return .unsignedLocalBuild
    }
}

private final class OnlineTransitionTracker: @unchecked Sendable {
    private let lock = NSLock()
    private var lastOnline: Bool?

    func shouldNotify(online: Bool) -> Bool {
        lock.withLock {
            let prev = lastOnline
            lastOnline = online
            if prev == nil {
                return !online
            }
            return prev != online
        }
    }
}

/// Bridges macOS sleep/wake (`NSWorkspace`) and network connectivity (`NWPathMonitor`)
/// directly into Rust Core lifecycle APIs.
@MainActor
public final class SystemLifecycleBridge {
    private var observers: [NSObjectProtocol] = []
    private let pathMonitor = NWPathMonitor()
    private let monitorQueue = DispatchQueue(label: "io.forgecue.network-monitor")
    private let onlineTracker = OnlineTransitionTracker()

    public init() {}

    public func start(
        onSleep: @escaping @Sendable () -> Void,
        onWake: @escaping @Sendable () -> Void,
        onNetworkChange: @escaping @Sendable (Bool) -> Void
    ) {
        let nc = NSWorkspace.shared.notificationCenter
        observers.append(
            nc.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { _ in onSleep() }
        )
        observers.append(
            nc.addObserver(forName: NSWorkspace.screensDidSleepNotification, object: nil, queue: .main) { _ in onSleep() }
        )
        observers.append(
            nc.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in onWake() }
        )
        observers.append(
            nc.addObserver(forName: NSWorkspace.screensDidWakeNotification, object: nil, queue: .main) { _ in onWake() }
        )

        let tracker = self.onlineTracker
        pathMonitor.pathUpdateHandler = { path in
            let online = (path.status == .satisfied)
            if tracker.shouldNotify(online: online) {
                onNetworkChange(online)
            }
        }
        pathMonitor.start(queue: monitorQueue)
    }

    public func stop() {
        let nc = NSWorkspace.shared.notificationCenter
        for obs in observers {
            nc.removeObserver(obs)
        }
        observers.removeAll()
        pathMonitor.cancel()
    }
}

/// Carbon global hotkey registration (e.g., `CommandOrControl+Shift+G`) for toggling the popover.
@MainActor
public final class GlobalHotKeyManager {
    private var hotKeyRef: EventHotKeyRef?
    private var eventHandlerRef: EventHandlerRef?
    private var callback: (() -> Void)?

    public init() {}

    public func register(accelerator: String, onTrigger: @escaping () -> Void) -> Bool {
        unregister()
        self.callback = onTrigger

        guard let (keyCode, modifiers) = parseAccelerator(accelerator) else {
            return false
        }

        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        let selfPtr = Unmanaged.passUnretained(self).toOpaque()
        let installStatus = InstallEventHandler(
            GetApplicationEventTarget(),
            { _, _, userData in
                guard let userData else { return noErr }
                let manager = Unmanaged<GlobalHotKeyManager>.fromOpaque(userData).takeUnretainedValue()
                Task { @MainActor in
                    manager.callback?()
                }
                return noErr
            },
            1,
            &eventType,
            selfPtr,
            &eventHandlerRef
        )
        guard installStatus == noErr else { return false }

        let hotKeyId = EventHotKeyID(signature: 0x4643_5545, id: 1)
        let regStatus = RegisterEventHotKey(
            keyCode,
            modifiers,
            hotKeyId,
            GetApplicationEventTarget(),
            0,
            &hotKeyRef
        )
        if regStatus != noErr {
            unregister()
            return false
        }
        return true
    }

    public func unregister() {
        if let hk = hotKeyRef {
            UnregisterEventHotKey(hk)
            hotKeyRef = nil
        }
        if let eh = eventHandlerRef {
            RemoveEventHandler(eh)
            eventHandlerRef = nil
        }
    }

    private func parseAccelerator(_ accel: String) -> (UInt32, UInt32)? {
        let parts = accel.split(separator: "+").map(String.init)
        guard let key = parts.last else { return nil }
        var mods: UInt32 = 0
        for p in parts.dropLast() {
            switch p {
            case "CommandOrControl", "Cmd", "Command": mods |= UInt32(cmdKey)
            case "Shift": mods |= UInt32(shiftKey)
            case "Alt", "Option": mods |= UInt32(optionKey)
            case "Control", "Ctrl": mods |= UInt32(controlKey)
            default: break
            }
        }
        guard let code = macKeyCode(for: key) else { return nil }
        return (code, mods)
    }

    private func macKeyCode(for key: String) -> UInt32? {
        let normalized = key.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let table: [String: UInt32] = [
            "A": 0x00, "S": 0x01, "D": 0x02, "F": 0x03, "H": 0x04, "G": 0x05, "Z": 0x06,
            "X": 0x07, "C": 0x08, "V": 0x09, "B": 0x0B, "Q": 0x0C, "W": 0x0D, "E": 0x0E,
            "R": 0x0F, "Y": 0x10, "T": 0x11, "1": 0x12, "2": 0x13, "3": 0x14, "4": 0x15,
            "6": 0x16, "5": 0x17, "9": 0x19, "7": 0x1A, "8": 0x1C, "0": 0x1D, "O": 0x1F,
            "U": 0x20, "I": 0x22, "P": 0x23, "L": 0x25, "J": 0x26, "K": 0x28, "N": 0x2D,
            "M": 0x2E, "SPACE": 0x31, "TAB": 0x30,
        ]
        return table[normalized]
    }
}
