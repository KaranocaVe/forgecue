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
    private static var liveRegularWindowNumbers: Set<Int> = []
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
            return isInboxWindow(keyWin)
        }

        store.onOpenMainWindow = {
            dismissMenuBarPopover()
            promoteToRegularAndActivate()
            openWindow(id: "inbox")
            bringWindowToFront(matching: isInboxWindow)
        }

        store.onOpenSettings = { [weak store] pane in
            if let pane {
                store?.selectedSettingsPane = pane
            }
            dismissMenuBarPopover()
            promoteToRegularAndActivate()
            openSettings()
            bringWindowToFront(matching: isSettingsWindow)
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
           isInboxWindow(keyWin)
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
            liveRegularWindowNumbers.remove(keyWin.windowNumber)
            keyWin.orderOut(nil)
            syncActivationPolicyFromWindows(ignoreGuard: true)
            return
        }
        promoteToRegularAndActivate()
        openWindow(id: "inbox")
        bringWindowToFront(matching: isInboxWindow)
    }

    /// Dismisses any visible `MenuBarExtra(.window)` panel so app windows, Settings, or Sparkle
    /// never open underneath a lingering menu bar popover (`popovers.md › Best practices`).
    static func dismissMenuBarPopover() {
        sharedStore?.onSwiftUIDismissMenuBarPopover?()
        for win in NSApp.windows where isMenuBarPopoverWindow(win) {
            if win.isVisible {
                win.orderOut(nil)
            }
        }
        sharedStore?.isMenuBarPopoverActive = false
        sharedStore?.isPopoverOpen = false
    }

    private static func isMenuBarPopoverWindow(_ window: NSWindow) -> Bool {
        let cls = NSStringFromClass(type(of: window))
        if cls.contains("MenuBarExtraWindow") {
            return true
        }
        if cls.contains("Popover") && !isInboxWindow(window) && !isSettingsWindow(window) {
            return true
        }
        return false
    }

    private static func isInboxWindow(_ window: NSWindow) -> Bool {
        if let id = window.identifier?.rawValue.lowercased(), id.contains("inbox") {
            return true
        }
        return false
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

    private static func isRegularCandidateWindow(_ win: NSWindow) -> Bool {
        guard win.level == .normal else { return false }
        let cls = NSStringFromClass(type(of: win))
        if cls.contains("StatusBar")
            || cls.contains("MenuBarExtra")
            || cls.contains("Popover")
            || cls.contains("Tooltip")
        {
            return false
        }
        return isInboxWindow(win) || isSettingsWindow(win) || win.canBecomeMain || win.styleMask.contains(.titled)
    }

    private static func isLiveRegularAppWindow(_ win: NSWindow) -> Bool {
        guard isRegularCandidateWindow(win) else { return false }
        if win.isVisible || win.isMiniaturized {
            return true
        }
        // When the user hides ForgeCue (`⌘H`), AppKit sets `isVisible = false` on all windows;
        // preserve `.regular` policy so the Dock icon and `⌘Tab` entry remain intact (`windows.md`).
        if NSApp.isHidden && liveRegularWindowNumbers.contains(win.windowNumber) {
            return true
        }
        return false
    }

    /// Bounded readiness waiter for newly opened SwiftUI scenes so cold-opened Inbox/Settings windows
    /// unhide, deminiaturize, and reliably become key without dropping behind other apps.
    private static func bringWindowToFront(matching predicate: @escaping @MainActor (NSWindow) -> Bool) {
        activationOrderTask?.cancel()
        activationOrderTask = Task { @MainActor in
            if NSApp.isHidden {
                NSApp.unhide(nil)
            }
            for _ in 0..<20 {
                if let win = NSApp.windows.first(where: predicate) {
                    if win.isMiniaturized {
                        win.deminiaturize(nil)
                    }
                    NSApp.activate()
                    win.makeKeyAndOrderFront(nil)
                    if let sheet = win.attachedSheet {
                        sheet.makeKeyAndOrderFront(nil)
                    }
                    liveRegularWindowNumbers.insert(win.windowNumber)
                    return
                }
                try? await Task.sleep(for: .milliseconds(20))
                if Task.isCancelled { return }
            }
            NSApp.activate()
        }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Register UNUserNotificationCenter delegate synchronously BEFORE any async work
        // so macOS never drops cold-launch notification clicks or quick actions.
        Self.sharedStore?.installNotificationDelegateEarly()

        NSApp.setActivationPolicy(.accessory)
        Self.sharedStore?.refreshSystemIntegrationStatuses()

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
        if let minimizedInbox = NSApp.windows.first(where: { Self.isInboxWindow($0) && $0.isMiniaturized }) {
            minimizedInbox.deminiaturize(nil)
            minimizedInbox.makeKeyAndOrderFront(nil)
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
        let winNumber = win?.windowNumber
        let wasPopover = win.map(Self.isMenuBarPopoverWindow) ?? false
        Task { @MainActor in
            if let winNumber {
                Self.liveRegularWindowNumbers.remove(winNumber)
            }
            if wasPopover {
                Self.sharedStore?.isMenuBarPopoverActive = false
                Self.sharedStore?.isPopoverOpen = false
            }
            try? await Task.sleep(for: .milliseconds(80))
            Self.syncActivationPolicyFromWindows()
        }
    }

    @objc private func handleWindowDidBecomeKey(_ note: Notification) {
        let win = note.object as? NSWindow
        let winNumber = win?.windowNumber
        let isPopover = win.map(Self.isMenuBarPopoverWindow) ?? false
        let isRegular = win.map(Self.isRegularCandidateWindow) ?? false
        if isPopover {
            Self.sharedStore?.isMenuBarPopoverActive = true
        } else if isRegular {
            if let winNumber {
                Self.liveRegularWindowNumbers.insert(winNumber)
            }
            Self.sharedStore?.isMenuBarPopoverActive = false
        }
        Self.syncActivationPolicyFromWindows()
    }

    @objc private func handleWindowDidResignKey(_ note: Notification) {
        let wasPopover = (note.object as? NSWindow).map(Self.isMenuBarPopoverWindow) ?? false
        if wasPopover {
            Self.sharedStore?.isMenuBarPopoverActive = false
        }
    }

    @objc private func handleAppDidBecomeActive(_ note: Notification) {
        Self.sharedStore?.refreshSystemIntegrationStatuses()
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let inboxOpen = NSApp.windows.contains { Self.isInboxWindow($0) && Self.isLiveRegularAppWindow($0) }
        UserDefaults.standard.set(inboxOpen, forKey: Self.inboxWasOpenDefaultsKey)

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
        let hasRegularWindow = NSApp.windows.contains(where: isLiveRegularAppWindow)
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
