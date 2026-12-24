import AppKit
import Foundation
import ServiceManagement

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
