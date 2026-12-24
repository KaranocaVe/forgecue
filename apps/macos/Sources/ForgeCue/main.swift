import AppKit
import ForgeCueAppCore
import ForgeCueFFI
import Foundation

@MainActor
final class ForgeCueAppDelegate: NSObject, NSApplicationDelegate {
    private var store: AppStore?
    private var mainMenuBuilder: MainMenuBuilder?
    private var menuBarCoordinator: MenuBarCoordinator?
    private var mainWindowController: MainWindowController?
    private var settingsWindowController: SettingsWindowController?

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Default resident menu bar mode: does not occupy the Dock until a regular window is opened.
        NSApp.setActivationPolicy(.accessory)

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
            let appStore = AppStore(engine: engine)
            let menuBuilder = MainMenuBuilder(store: appStore)
            menuBuilder.installMainMenu()

            let mainWindow = MainWindowController(store: appStore) { [weak self] in
                self?.syncActivationPolicy()
            }
            let settingsWindow = SettingsWindowController(store: appStore) { [weak self] in
                self?.syncActivationPolicy()
            }
            let menuBar = MenuBarCoordinator(store: appStore)

            appStore.onMenuBarNeedsUpdate = { [weak menuBar] pres in
                menuBar?.applyStatusPresentation(pres)
            }
            appStore.onTogglePopover = { [weak menuBar] in
                menuBar?.togglePopover()
            }
            appStore.onShowPopover = { [weak menuBar] in
                menuBar?.showPopover()
            }
            appStore.onOpenMainWindow = { [weak menuBar, weak mainWindow] in
                menuBar?.closePopover()
                mainWindow?.show()
            }
            appStore.onOpenSettings = { [weak menuBar, weak settingsWindow] pane in
                menuBar?.closePopover()
                settingsWindow?.show(pane: pane)
            }
            appStore.onMainMenuNeedsUpdate = { [weak menuBuilder, weak settingsWindow] in
                menuBuilder?.refreshLanguageIfNeeded()
                settingsWindow?.refreshLocalizedTitles()
            }

            self.store = appStore
            self.mainMenuBuilder = menuBuilder
            self.menuBarCoordinator = menuBar
            self.mainWindowController = mainWindow
            self.settingsWindowController = settingsWindow

            Task { @MainActor in
                await appStore.start()
            }
        } catch {
            let alert = NSAlert()
            alert.alertStyle = .critical
            alert.messageText = L10n.t("alert.core_init_failed.title", language: AppLanguage.resolveEffective(preference: nil))
            alert.informativeText = error.localizedDescription
            alert.runModal()
            NSApp.terminate(nil)
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag {
            mainWindowController?.show()
        }
        return true
    }

    func applicationWillTerminate(_ notification: Notification) {
        menuBarCoordinator?.cleanup()
        mainWindowController?.close()
        settingsWindowController?.close()
        if let appStore = store {
            let sem = DispatchSemaphore(value: 0)
            Task { @MainActor in
                await appStore.shutdown()
                sem.signal()
            }
            _ = sem.wait(timeout: .now() + .seconds(2))
        }
    }

    /// Promotes to `.regular` while a primary or Settings window is visible so the macOS Main Menu Bar
    /// and Command-Tab work seamlessly, returning to quiet `.accessory` menu bar mode when closed.
    private func syncActivationPolicy() {
        let hasWindow = (mainWindowController?.isVisible == true) || (settingsWindowController?.isVisible == true)
        let target: NSApplication.ActivationPolicy = hasWindow ? .regular : .accessory
        if NSApp.activationPolicy() != target {
            NSApp.setActivationPolicy(target)
            if target == .regular {
                NSApp.activate(ignoringOtherApps: true)
            }
        }
    }
}

let app = NSApplication.shared
let delegate = ForgeCueAppDelegate()
app.delegate = delegate
app.run()
