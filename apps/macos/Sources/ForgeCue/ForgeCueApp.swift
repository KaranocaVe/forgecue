import AppKit
import ForgeCueAppCore
import ForgeCueFFI
import Foundation
import SwiftUI

/// Pure SwiftUI macOS application entry point (`@main struct ForgeCueApp: App`).
///
/// Hosts three native macOS scenes with automatic macOS 26/27 Liquid Glass adoption:
/// 1. `MenuBarExtra(..., style: .window)` — resident menu bar floating inbox.
/// 2. `Window(id: "inbox")` — full 3-column Apple Mail-inspired resizable Inbox window.
/// 3. `Settings` — native macOS Settings window with top Liquid Glass tab bar.
@main
struct ForgeCueApp: App {
    @NSApplicationDelegateAdaptor(AppLifecycleDelegate.self) private var appDelegate
    @State private var store: AppStore

    init() {
        do {
            let engine = try FfiEngine(
                config: FfiEngineConfig(
                    storageDir: nil,
                    configPath: nil,
                    inMemoryStorage: false,
                    inMemoryCredentials: false,
                    enableBackgroundScheduler: true
                )
            )
            let createdStore = AppStore(engine: engine)
            AppLifecycleDelegate.sharedStore = createdStore
            _store = State(initialValue: createdStore)
        } catch {
            let lang = AppLanguage.resolveEffective(preference: nil)
            let app = NSApplication.shared
            app.setActivationPolicy(.regular)
            let alert = NSAlert()
            alert.alertStyle = .critical
            alert.messageText = L10n.t("alert.core_init_failed.title", language: lang)
            alert.informativeText = L10n.presentError(error, language: lang)
            alert.runModal()
            exit(EXIT_FAILURE)
        }
    }

    var body: some Scene {
        // Scene 1: Native Menu Bar Liquid Glass Window
        MenuBarExtra {
            SceneActionBinder(store: store) {
                MenuBarInboxView(store: store)
            }
        } label: {
            MenuBarStatusLabel(store: store)
        }
        .menuBarExtraStyle(.window)

        // Scene 2: Full Resizable 3-Column Inbox Window (titled by view, never app name per `toolbars.md`)
        Window(L10n.t("nav.inbox", language: store.effectiveLanguage), id: "inbox") {
            SceneActionBinder(store: store) {
                MainInboxView(store: store)
            }
        }
        .defaultSize(width: 1180, height: 740)
        .windowToolbarStyle(.unified)
        .commands {
            ForgeCueCommands(
                store: store,
                openInboxWindow: { store.onOpenMainWindow?() },
                openSettingsWindow: { pane in store.openSettings(pane: pane) }
            )
        }

        // Scene 3: Native macOS Tabbed Settings Window (`settings.md › Desktop (macOS)`)
        Settings {
            SceneActionBinder(store: store) {
                SettingsWindowView(store: store)
            }
        }
    }
}

/// Renders the dynamic Menu Bar status item icon/count and wires persistent SwiftUI scene
/// environment actions immediately on app launch (this view stays mounted for the app lifetime).
private struct MenuBarStatusLabel: View {
    @Bindable var store: AppStore
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings

    var body: some View {
        let presentation = store.menuBarPresentation
        HStack(spacing: 4) {
            Image(systemName: presentation.symbolName)
                .symbolRenderingMode(.hierarchical)
            if !presentation.titleText.isEmpty {
                Text(presentation.titleText)
                    .monospacedDigit()
            }
        }
        .accessibilityLabel(presentation.accessibilityDescription)
        .task {
            AppLifecycleDelegate.wireSceneActions(
                store: store,
                openWindow: openWindow,
                openSettings: openSettings,
                isPersistent: true
            )
            await AppLifecycleDelegate.bootstrapIfNeeded(store: store)
        }
    }
}

/// Bootstraps SwiftUI scene actions as a fallback if a window appears before `MenuBarStatusLabel`,
/// without ever overwriting live persistent actions with detached popover closures.
private struct SceneActionBinder<Content: View>: View {
    @Bindable var store: AppStore
    @Environment(\.openWindow) private var openWindow
    @Environment(\.openSettings) private var openSettings
    private let content: () -> Content

    init(store: AppStore, @ViewBuilder content: @escaping () -> Content) {
        self.store = store
        self.content = content
    }

    var body: some View {
        content()
            .onAppear {
                AppLifecycleDelegate.wireSceneActions(
                    store: store,
                    openWindow: openWindow,
                    openSettings: openSettings,
                    isPersistent: false
                )
            }
    }
}

/// Minimal AppKit lifecycle adaptor strictly scoped to:
/// 1. Synchronous `UNUserNotificationCenter` delegate installation before any `await`,
/// 2. `.accessory` <-> `.regular` Dock/menu bar policy transitions (`LSUIElement = YES`),
/// 3. Live System Settings status refresh on app activation,
/// 4. Graceful Rust Core shutdown on app termination,
/// 5. Reopening/toggling the Inbox window on Dock click and global shortcut (`⇧⌘G`).
@MainActor
final class AppLifecycleDelegate: NSObject, NSApplicationDelegate {
    static weak var sharedStore: AppStore?
    private static var hasBootstrapped = false
    private static var hasPersistentSceneActions = false
    private static var suppressAccessoryRevertUntil: Date?
    private static var postGuardSyncTask: Task<Void, Never>?
    private var windowObservers: [NSObjectProtocol] = []

    static func wireSceneActions(
        store: AppStore,
        openWindow: OpenWindowAction,
        openSettings: OpenSettingsAction,
        isPersistent: Bool
    ) {
        if !isPersistent && (hasPersistentSceneActions || store.onOpenMainWindow != nil) {
            return
        }
        if isPersistent {
            hasPersistentSceneActions = true
        }

        store.onOpenMainWindow = {
            promoteToRegularAndActivate()
            openWindow(id: "inbox")
            DispatchQueue.main.async {
                activateForeground()
                NSApp.windows.first(where: isInboxWindow)?.makeKeyAndOrderFront(nil)
            }
        }

        store.onOpenSettings = { [weak store] pane in
            if let pane {
                store?.selectedSettingsPane = pane
            }
            promoteToRegularAndActivate()
            openSettings()
            DispatchQueue.main.async {
                activateForeground()
                NSApp.windows.first(where: isSettingsWindow)?.makeKeyAndOrderFront(nil)
            }
        }

        store.onToggleMenuBarPopover = {
            togglePrimaryInboxWindow(openWindow: openWindow)
        }

        if store.pendingOpenMainWindow {
            store.pendingOpenMainWindow = false
            store.onOpenMainWindow?()
        }
    }

    /// Global shortcut handler (`⇧⌘G`): orders out ONLY the Inbox window if the Inbox window itself
    /// is frontmost (keeping Settings visible and cleanly reverting Dock policy if no other window
    /// remains open); otherwise promotes and brings the Inbox window to the foreground.
    static func togglePrimaryInboxWindow(openWindow: OpenWindowAction) {
        if NSApp.isActive,
           let keyWin = NSApp.keyWindow,
           keyWin.isVisible,
           keyWin.level == .normal,
           isInboxWindow(keyWin)
        {
            suppressAccessoryRevertUntil = nil
            postGuardSyncTask?.cancel()
            postGuardSyncTask = nil
            keyWin.orderOut(nil)
            syncActivationPolicyFromWindows(ignoreGuard: true)
            return
        }
        promoteToRegularAndActivate()
        openWindow(id: "inbox")
        DispatchQueue.main.async {
            activateForeground()
            NSApp.windows.first(where: isInboxWindow)?.makeKeyAndOrderFront(nil)
        }
    }

    private static func isInboxWindow(_ window: NSWindow) -> Bool {
        if let id = window.identifier?.rawValue.lowercased(), id.contains("inbox") {
            return true
        }
        if isSettingsWindow(window) {
            return false
        }
        let cls = NSStringFromClass(type(of: window))
        if cls.contains("StatusBar") || cls.contains("MenuBarExtra") || cls.contains("Popover") {
            return false
        }
        return window.canBecomeMain && window.styleMask.contains(.resizable)
    }

    private static func isSettingsWindow(_ window: NSWindow) -> Bool {
        if let id = window.identifier?.rawValue.lowercased(),
           id.contains("settings") || id.contains("preferences")
        {
            return true
        }
        let cls = NSStringFromClass(type(of: window))
        return cls.contains("Settings") || cls.contains("Preferences")
    }

    private static func isRegularAppWindow(_ win: NSWindow) -> Bool {
        guard win.isVisible, win.level == .normal else { return false }
        let cls = NSStringFromClass(type(of: win))
        if cls.contains("StatusBar")
            || cls.contains("MenuBarExtra")
            || cls.contains("Popover")
            || cls.contains("Tooltip")
        {
            return false
        }
        return win.canBecomeMain || win.styleMask.contains(.titled)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Register UNUserNotificationCenter delegate synchronously BEFORE any async work
        // so macOS never drops cold-launch notification clicks or quick actions.
        Self.sharedStore?.installNotificationDelegateEarly()

        NSApp.setActivationPolicy(.accessory)
        Self.sharedStore?.refreshSystemIntegrationStatuses()

        let nc = NotificationCenter.default
        windowObservers.append(
            nc.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { _ in
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(80))
                    AppLifecycleDelegate.syncActivationPolicyFromWindows()
                }
            }
        )
        windowObservers.append(
            nc.addObserver(forName: NSWindow.didBecomeKeyNotification, object: nil, queue: .main) { _ in
                Task { @MainActor in
                    AppLifecycleDelegate.syncActivationPolicyFromWindows()
                }
            }
        )
        windowObservers.append(
            nc.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { _ in
                Task { @MainActor in
                    Self.sharedStore?.refreshSystemIntegrationStatuses()
                }
            }
        )

        // Guarantee Rust Core starts immediately on launch even before any user interaction
        Task { @MainActor in
            if let store = Self.sharedStore {
                await Self.bootstrapIfNeeded(store: store)
            }
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag {
            Self.sharedStore?.onOpenMainWindow?()
        }
        return true
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        for obs in windowObservers {
            NotificationCenter.default.removeObserver(obs)
        }
        windowObservers.removeAll()
        Self.postGuardSyncTask?.cancel()
        Self.postGuardSyncTask = nil

        guard let store = Self.sharedStore else {
            return .terminateNow
        }

        Task { @MainActor in
            var replied = false
            let finish = {
                guard !replied else { return }
                replied = true
                sender.reply(toApplicationShouldTerminate: true)
            }

            let timeoutTask = Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(1500))
                finish()
            }

            await store.shutdown()
            timeoutTask.cancel()
            finish()
        }
        return .terminateLater
    }

    private static func activateForeground() {
        NSRunningApplication.current.activate(options: [.activateAllWindows])
        NSApp.activate(ignoringOtherApps: true)
    }

    static func promoteToRegularAndActivate() {
        suppressAccessoryRevertUntil = Date().addingTimeInterval(0.45)
        if NSApp.activationPolicy() != .regular {
            NSApp.setActivationPolicy(.regular)
        }
        activateForeground()

        postGuardSyncTask?.cancel()
        postGuardSyncTask = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(500))
            guard !Task.isCancelled else { return }
            syncActivationPolicyFromWindows()
        }
    }

    static func syncActivationPolicyFromWindows(ignoreGuard: Bool = false) {
        let hasRegularWindow = NSApp.windows.contains(where: isRegularAppWindow)
        if !hasRegularWindow,
           !ignoreGuard,
           let guardUntil = suppressAccessoryRevertUntil,
           Date() < guardUntil
        {
            return
        }
        let target: NSApplication.ActivationPolicy = hasRegularWindow ? .regular : .accessory
        if NSApp.activationPolicy() != target {
            NSApp.setActivationPolicy(target)
        }
    }

    static func bootstrapIfNeeded(store: AppStore) async {
        guard !hasBootstrapped else { return }
        hasBootstrapped = true
        await store.start()
    }
}
