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
                openSettingsWindow: { pane in store.openSettings(pane: pane) },
                openHelpWindow: { store.presentHelpSheet() }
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
                .accessibilityLabel(presentation.accessibilityDescription)
            if !presentation.titleText.isEmpty {
                Text(presentation.titleText)
                    .monospacedDigit()
            }
        }
        .accessibilityElement(children: .ignore)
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
/// 2. `.accessory` <-> `.regular` Dock/menu bar policy transitions honoring minimized/hidden windows,
/// 3. Dismissing `MenuBarExtra(.window)` whenever opening Inbox, Settings, or Sparkle (`popovers.md`),
/// 4. Safe full-screen / attached-sheet global shortcut handling & Dock menu (`dock-menus.md`),
/// 5. Launch state restoration (`launching.md`) & graceful Rust Core shutdown on termination.
@MainActor
final class AppLifecycleDelegate: NSObject, NSApplicationDelegate {
    private static let inboxWasOpenDefaultsKey = "forgecue.window.inboxWasOpen"

    static weak var sharedStore: AppStore?
    private static var hasBootstrapped = false
    private static var hasPersistentSceneActions = false
    private static var suppressAccessoryRevertUntil: Date?
    private static var postGuardSyncTask: Task<Void, Never>?
    private static var activationOrderTask: Task<Void, Never>?
    private var hasRegisteredWindowObservers = false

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

        store.onDismissMenuBarPopover = {
            dismissMenuBarPopover()
        }

        store.onBeforePresentUpdaterUI = {
            dismissMenuBarPopover()
            promoteToRegularAndActivate()
        }

        store.isViewingInboxWindow = {
            guard NSApp.isActive, let keyWin = NSApp.keyWindow else { return false }
            return WindowRegistry.shared.role(for: keyWin) == .main
        }

        store.onOpenMainWindow = {
            dismissMenuBarPopover()
            promoteToRegularAndActivate()
            openWindow(id: "inbox")
            bringWindowToFront(role: .main)
        }

        store.onOpenSettings = { [weak store] pane in
            if let pane {
                store?.selectedSettingsPane = pane
            }
            dismissMenuBarPopover()
            promoteToRegularAndActivate()
            openSettings()
            bringWindowToFront(role: .settings)
        }

        store.onToggleMenuBarPopover = {
            togglePrimaryInboxWindow(openWindow: openWindow)
        }

        if store.pendingOpenMainWindow {
            store.pendingOpenMainWindow = false
            store.onOpenMainWindow?()
        } else if isPersistent, UserDefaults.standard.bool(forKey: inboxWasOpenDefaultsKey) {
            // Restore main Inbox window if it was open before the previous quit (`launching.md`).
            store.onOpenMainWindow?()
        }
    }

    /// Global shortcut handler: hides/orders out ONLY a non-fullscreen, sheet-free frontmost Inbox
    /// window; never rips away a Full Screen Space (`going-full-screen.md`) or attached sheet.
    static func togglePrimaryInboxWindow(openWindow: OpenWindowAction) {
        dismissMenuBarPopover()
        if NSApp.isActive,
           let keyWin = NSApp.keyWindow,
           keyWin.isVisible,
           keyWin.level == .normal,
           WindowRegistry.shared.role(for: keyWin) == .main
        {
            if keyWin.styleMask.contains(.fullScreen) {
                NSApp.hide(nil)
                return
            }
            if let sheet = keyWin.attachedSheet {
                sheet.makeKeyAndOrderFront(nil)
                return
            }
            suppressAccessoryRevertUntil = nil
            postGuardSyncTask?.cancel()
            postGuardSyncTask = nil
            WindowRegistry.shared.markWindowOrderedOut(keyWin)
            keyWin.orderOut(nil)
            syncActivationPolicyFromWindows(ignoreGuard: true)
            return
        }
        promoteToRegularAndActivate()
        openWindow(id: "inbox")
        bringWindowToFront(role: .main)
    }

    /// Dismisses any visible `MenuBarExtra(.window)` panel so app windows, Settings, or Sparkle
    /// never open underneath a lingering menu bar popover (`popovers.md › Best practices`).
    static func dismissMenuBarPopover() {
        sharedStore?.onSwiftUIDismissMenuBarPopover?()
        WindowRegistry.shared.dismissPopover()
        sharedStore?.isMenuBarPopoverActive = false
        sharedStore?.isPopoverOpen = false
    }

    /// Deterministic readiness waiter backed by `WindowRegistry` (zero private-class polling).
    private static func bringWindowToFront(role: ForgeCueWindowRole) {
        activationOrderTask?.cancel()
        activationOrderTask = Task { @MainActor in
            await WindowRegistry.shared.bringToFront(role: role)
            syncActivationPolicyFromWindows()
        }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Register UNUserNotificationCenter delegate synchronously BEFORE any async work
        // so macOS never drops cold-launch notification clicks or quick actions.
        Self.sharedStore?.installNotificationDelegateEarly()

        NSApp.setActivationPolicy(.accessory)
        Self.sharedStore?.refreshSystemIntegrationStatuses()

        WindowRegistry.shared.onWindowRegistered = { _, role in
            if role.isRegularAppWindow {
                Self.syncActivationPolicyFromWindows()
            }
        }

        let nc = NotificationCenter.default
        if !hasRegisteredWindowObservers {
            hasRegisteredWindowObservers = true
            nc.addObserver(self, selector: #selector(handleWindowWillClose(_:)), name: NSWindow.willCloseNotification, object: nil)
            nc.addObserver(self, selector: #selector(handleWindowDidBecomeKey(_:)), name: NSWindow.didBecomeKeyNotification, object: nil)
            nc.addObserver(self, selector: #selector(handleWindowDidResignKey(_:)), name: NSWindow.didResignKeyNotification, object: nil)
            nc.addObserver(self, selector: #selector(handleAppDidBecomeActive(_:)), name: NSApplication.didBecomeActiveNotification, object: nil)
        }

        // Guarantee Rust Core starts immediately on launch even before any user interaction
        Task { @MainActor in
            if let store = Self.sharedStore {
                await Self.bootstrapIfNeeded(store: store)
            }
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if NSApp.isHidden {
            NSApp.unhide(nil)
        }
        if let mainWin = WindowRegistry.shared.window(for: .main), mainWin.isMiniaturized {
            mainWin.deminiaturize(nil)
            mainWin.makeKeyAndOrderFront(nil)
            return true
        }
        if !flag {
            Self.sharedStore?.onOpenMainWindow?()
        }
        return true
    }

    /// Native macOS Dock right-click menu when Dock icon is visible (`dock-menus.md`).
    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        guard let store = Self.sharedStore else { return nil }
        let lang = store.effectiveLanguage
        let menu = NSMenu()

        let openItem = NSMenuItem(
            title: L10n.t("action.open_window", language: lang),
            action: #selector(dockOpenInbox),
            keyEquivalent: ""
        )
        openItem.target = self
        menu.addItem(openItem)

        let refreshItem = NSMenuItem(
            title: L10n.t("action.refresh", language: lang),
            action: #selector(dockRefresh),
            keyEquivalent: ""
        )
        refreshItem.target = self
        refreshItem.isEnabled = !store.snapshot.accounts.isEmpty && !store.syncProgress.inProgress
        menu.addItem(refreshItem)

        menu.addItem(.separator())

        let settingsItem = NSMenuItem(
            title: L10n.t("menu.settings", language: lang),
            action: #selector(dockOpenSettings),
            keyEquivalent: ""
        )
        settingsItem.target = self
        menu.addItem(settingsItem)

        return menu
    }

    @objc private func dockOpenInbox() {
        Self.sharedStore?.onOpenMainWindow?()
    }

    @objc private func dockRefresh() {
        guard let store = Self.sharedStore else { return }
        Task { @MainActor in
            await store.refreshNow(force: true)
        }
    }

    @objc private func dockOpenSettings() {
        Self.sharedStore?.openSettings(pane: nil)
    }

    @objc private func handleWindowWillClose(_ note: Notification) {
        let win = note.object as? NSWindow
        let role = win.flatMap { WindowRegistry.shared.role(for: $0) }
        Task { @MainActor in
            if let win {
                WindowRegistry.shared.markWindowClosed(win)
            }
            if role == .popover {
                Self.sharedStore?.isMenuBarPopoverActive = false
                Self.sharedStore?.isPopoverOpen = false
            }
            try? await Task.sleep(for: .milliseconds(80))
            Self.syncActivationPolicyFromWindows()
        }
    }

    @objc private func handleWindowDidBecomeKey(_ note: Notification) {
        guard let win = note.object as? NSWindow else {
            Self.syncActivationPolicyFromWindows()
            return
        }
        if let role = WindowRegistry.shared.role(for: win) {
            switch role {
            case .popover:
                Self.sharedStore?.isMenuBarPopoverActive = true
            case .main, .settings:
                WindowRegistry.shared.markRegularWindowLive(win)
                Self.sharedStore?.isMenuBarPopoverActive = false
            }
        }
        Self.syncActivationPolicyFromWindows()
    }

    @objc private func handleWindowDidResignKey(_ note: Notification) {
        if let win = note.object as? NSWindow,
           WindowRegistry.shared.role(for: win) == .popover
        {
            Self.sharedStore?.isMenuBarPopoverActive = false
        }
    }

    @objc private func handleAppDidBecomeActive(_ note: Notification) {
        Self.sharedStore?.refreshSystemIntegrationStatuses()
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let inboxOpen = WindowRegistry.shared.window(for: .main)
            .map { WindowRegistry.shared.isLiveRegularAppWindow($0) } ?? false
        UserDefaults.standard.set(inboxOpen, forKey: Self.inboxWasOpenDefaultsKey)

        WindowRegistry.shared.onWindowRegistered = nil
        if hasRegisteredWindowObservers {
            NotificationCenter.default.removeObserver(self)
            hasRegisteredWindowObservers = false
        }
        Self.postGuardSyncTask?.cancel()
        Self.postGuardSyncTask = nil
        Self.activationOrderTask?.cancel()
        Self.activationOrderTask = nil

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
                try? await Task.sleep(for: .milliseconds(2000))
                finish()
            }

            await store.shutdown()
            timeoutTask.cancel()
            finish()
        }
        return .terminateLater
    }

    static func promoteToRegularAndActivate() {
        suppressAccessoryRevertUntil = Date().addingTimeInterval(0.45)
        if NSApp.activationPolicy() != .regular {
            NSApp.setActivationPolicy(.regular)
        }
        NSApp.activate()

        postGuardSyncTask?.cancel()
        postGuardSyncTask = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(500))
            guard !Task.isCancelled else { return }
            syncActivationPolicyFromWindows()
        }
    }

    static func syncActivationPolicyFromWindows(ignoreGuard: Bool = false) {
        let hasRegularWindow = WindowRegistry.shared.hasLiveRegularAppWindow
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
