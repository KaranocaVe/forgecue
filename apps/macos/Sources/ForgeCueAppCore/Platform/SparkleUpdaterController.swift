import AppKit
import Combine
import Foundation
import Observation
import Sparkle

/// Pure policy mapping between ForgeCue's portable `platform.automaticUpdates` setting
/// (`"disabled"`, `"default"`, `"enabled"`) and Sparkle 2's updater properties.
public struct SparkleUpdatePolicy: Equatable, Sendable {
    public let automaticallyChecksForUpdates: Bool
    public let automaticallyDownloadsUpdates: Bool

    public init(
        automaticallyChecksForUpdates: Bool,
        automaticallyDownloadsUpdates: Bool
    ) {
        self.automaticallyChecksForUpdates = automaticallyChecksForUpdates
        self.automaticallyDownloadsUpdates = automaticallyDownloadsUpdates
    }

    public static func resolve(tag: String) -> SparkleUpdatePolicy {
        switch tag.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "disabled":
            return SparkleUpdatePolicy(
                automaticallyChecksForUpdates: false,
                automaticallyDownloadsUpdates: false
            )
        case "enabled":
            return SparkleUpdatePolicy(
                automaticallyChecksForUpdates: true,
                automaticallyDownloadsUpdates: true
            )
        default:
            return SparkleUpdatePolicy(
                automaticallyChecksForUpdates: true,
                automaticallyDownloadsUpdates: false
            )
        }
    }

    /// Pure decision for whether Sparkle should display an interactive update alert:
    /// user-initiated checks ALWAYS display UI; scheduled background checks honor
    /// `platform.showUpdateNotifications`.
    public static func shouldPresentUpdatePrompt(
        showUpdateNotifications: Bool,
        userInitiated: Bool
    ) -> Bool {
        userInitiated || showUpdateNotifications
    }
}

/// `@MainActor @Observable` wrapper around Sparkle 2 (`SPUStandardUpdaterController`).
///
/// Safety guarantees:
/// - NEVER instantiates Sparkle outside a real `.app` bundle or when `SUFeedURL` / `SUPublicEDKey`
///   are missing (prevents Sparkle misconfiguration alerts and crashes in `swift test` / dev runs).
/// - NEVER overwrites Sparkle's `NSUserDefaults` preferences on launch; only mutates
///   `automaticallyChecksForUpdates` / `automaticallyDownloadsUpdates` when the user actively
///   changes the policy in Settings.
/// - Promotes `LSUIElement` menu bar app to foreground before user-initiated `checkForUpdates()`
///   so Sparkle's dialog is never hidden behind other applications.
/// - Honors `platform.showUpdateNotifications` honestly via Sparkle's gentle scheduled update
///   reminder delegate hooks without blocking silent auto-downloads or manual checks.
@Observable
@MainActor
public final class SparkleUpdaterController {
    public private(set) var isConfigured: Bool = false
    public private(set) var canCheckForUpdates: Bool = false
    public private(set) var feedUrl: String?
    public private(set) var hasPendingScheduledUpdate: Bool = false

    @ObservationIgnored private var updaterController: SPUStandardUpdaterController?
    @ObservationIgnored private var delegateBridge: SparkleDelegateBridge?
    @ObservationIgnored private var canCheckCancellable: AnyCancellable?
    @ObservationIgnored private var shouldShowUpdateNotifications: @MainActor () -> Bool = { true }
    @ObservationIgnored private var onBeforePresentUI: (@MainActor () -> Void)?
    @ObservationIgnored private var hasStarted: Bool = false

    public init() {}

    /// Inspect bundle metadata and start Sparkle if and only if running inside a Sparkle-configured
    /// `.app` bundle. Idempotent across repeated calls. Reconciles explicit `automaticUpdates` policy
    /// from `config.json` on startup so Settings UI and Sparkle runtime stay synchronized (`launching.md`).
    public func start(
        initialAutomaticUpdatesPolicy: String? = nil,
        onBeforePresentUI: (@MainActor () -> Void)? = nil,
        shouldShowUpdateNotifications: @escaping @MainActor () -> Bool
    ) {
        self.shouldShowUpdateNotifications = shouldShowUpdateNotifications
        if let onBeforePresentUI {
            self.onBeforePresentUI = onBeforePresentUI
        }
        guard !hasStarted else { return }

        guard UpdateAvailability.isBundledApp(),
              case .sparkleConfigured(let configuredFeedUrl) = UpdateAvailability.inspect()
        else {
            isConfigured = false
            canCheckForUpdates = false
            feedUrl = nil
            hasPendingScheduledUpdate = false
            return
        }

        hasStarted = true
        feedUrl = configuredFeedUrl

        let bridge = SparkleDelegateBridge(
            shouldShowUpdateNotifications: { [weak self] in
                self?.shouldShowUpdateNotifications() ?? true
            },
            onPendingScheduledUpdateChanged: { [weak self] pending in
                self?.hasPendingScheduledUpdate = pending
            }
        )
        self.delegateBridge = bridge

        let controller = SPUStandardUpdaterController(
            startingUpdater: true,
            updaterDelegate: bridge,
            userDriverDelegate: bridge
        )
        self.updaterController = controller
        self.isConfigured = true
        self.canCheckForUpdates = controller.updater.canCheckForUpdates

        if let initialPolicy = initialAutomaticUpdatesPolicy,
           initialPolicy.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() != "default"
        {
            applyAutomaticUpdatesPolicy(initialPolicy)
        }

        self.canCheckCancellable = controller.updater
            .publisher(for: \.canCheckForUpdates)
            .receive(on: RunLoop.main)
            .sink { [weak self] canCheck in
                Task { @MainActor [weak self] in
                    self?.canCheckForUpdates = canCheck
                }
            }
    }

    /// Trigger a user-initiated update check, dismissing any open Menu Bar popover and
    /// promoting the app cleanly to `.regular` foreground so Sparkle never opens beneath a popover.
    public func checkForUpdates() {
        guard let controller = updaterController, canCheckForUpdates else { return }
        onBeforePresentUI?()
        NSApp.activate()
        controller.checkForUpdates(nil)
    }

    /// Apply a user-selected automatic updates policy from Settings (`"disabled"`, `"default"`, `"enabled"`).
    /// Must ONLY be called when the user actively changes the Settings picker — never on app launch.
    public func applyAutomaticUpdatesPolicy(_ policyTag: String) {
        guard let updater = updaterController?.updater else { return }
        let policy = SparkleUpdatePolicy.resolve(tag: policyTag)
        updater.automaticallyChecksForUpdates = policy.automaticallyChecksForUpdates
        updater.automaticallyDownloadsUpdates = policy.automaticallyDownloadsUpdates
    }
}

/// Strongly retained NSObject delegate bridging `SPUUpdaterDelegate` (`@MainActor`) and
/// `SPUStandardUserDriverDelegate` (non-isolated ObjC protocol invoked on main thread by Sparkle)
/// cleanly under Swift 6 strict concurrency.
@MainActor
private final class SparkleDelegateBridge: NSObject, SPUUpdaterDelegate, SPUStandardUserDriverDelegate {
    private let shouldShowUpdateNotifications: @MainActor () -> Bool
    private let onPendingScheduledUpdateChanged: @MainActor (Bool) -> Void

    init(
        shouldShowUpdateNotifications: @escaping @MainActor () -> Bool,
        onPendingScheduledUpdateChanged: @escaping @MainActor (Bool) -> Void
    ) {
        self.shouldShowUpdateNotifications = shouldShowUpdateNotifications
        self.onPendingScheduledUpdateChanged = onPendingScheduledUpdateChanged
        super.init()
    }

    nonisolated var supportsGentleScheduledUpdateReminders: Bool {
        true
    }

    /// Called by Sparkle ONLY for scheduled background update checks (never for user-initiated checks).
    /// When `showUpdateNotifications` is false, suppresses Sparkle's interactive popup while keeping
    /// the update ready for silent install-on-quit (if enabled) or immediate presentation when the user
    /// triggers "Check for Updates…".
    nonisolated func standardUserDriverShouldHandleShowingScheduledUpdate(
        _ update: SUAppcastItem,
        andInImmediateFocus immediateFocus: Bool
    ) -> Bool {
        MainActor.assumeIsolated {
            SparkleUpdatePolicy.shouldPresentUpdatePrompt(
                showUpdateNotifications: shouldShowUpdateNotifications(),
                userInitiated: false
            )
        }
    }

    nonisolated func standardUserDriverWillHandleShowingUpdate(
        _ handleShowingUpdate: Bool,
        forUpdate update: SUAppcastItem,
        state: SPUUserUpdateState
    ) {
        let suppressedScheduled = !handleShowingUpdate && !state.userInitiated
        MainActor.assumeIsolated {
            onPendingScheduledUpdateChanged(suppressedScheduled)
        }
    }

    nonisolated func standardUserDriverDidReceiveUserAttention(forUpdate update: SUAppcastItem) {
        MainActor.assumeIsolated {
            onPendingScheduledUpdateChanged(false)
        }
    }

    nonisolated func standardUserDriverWillFinishUpdateSession() {
        MainActor.assumeIsolated {
            onPendingScheduledUpdateChanged(false)
        }
    }
}
