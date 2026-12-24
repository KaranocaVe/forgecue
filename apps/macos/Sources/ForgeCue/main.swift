import AppKit
import ForgeCueAppCore
import ForgeCueFFI
import Foundation

@MainActor
final class ForgeCueAppDelegate: NSObject, NSApplicationDelegate {
    private var model: AppModel?
    private var menuBarController: MenuBarController?

    func applicationDidFinishLaunching(_ notification: Notification) {
        // Menu bar application: do not occupy the Dock by default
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
            let appModel = AppModel(engine: engine)
            let controller = MenuBarController(model: appModel)
            self.model = appModel
            self.menuBarController = controller

            Task { @MainActor in
                await appModel.start()
            }
        } catch {
            let alert = NSAlert()
            alert.alertStyle = .critical
            alert.messageText = "Failed to initialize ForgeCue Core"
            alert.informativeText = error.localizedDescription
            alert.runModal()
            NSApp.terminate(nil)
        }
    }

    func applicationWillTerminate(_ notification: Notification) {
        menuBarController?.cleanup()
        if let appModel = model {
            let sem = DispatchSemaphore(value: 0)
            Task { @MainActor in
                await appModel.shutdown()
                sem.signal()
            }
            _ = sem.wait(timeout: .now() + .seconds(2))
        }
    }
}

let app = NSApplication.shared
let delegate = ForgeCueAppDelegate()
app.delegate = delegate
app.run()
