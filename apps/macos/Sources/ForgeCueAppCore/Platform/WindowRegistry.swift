import AppKit
import SwiftUI

/// Explicit ForgeCue macOS scene window roles tracked deterministically via
/// `NSUserInterfaceItemIdentifier` instead of private SwiftUI/AppKit class-name heuristics.
public enum ForgeCueWindowRole: String, CaseIterable, Hashable, Sendable {
    case main = "forgecue.main"
    case settings = "forgecue.settings"
    case popover = "forgecue.popover"

    public var identifier: NSUserInterfaceItemIdentifier {
        NSUserInterfaceItemIdentifier(rawValue)
    }

    public var isRegularAppWindow: Bool {
        switch self {
        case .main, .settings: return true
        case .popover: return false
        }
    }
}

/// Deterministic `@MainActor` `NSWindow` registry backed by explicit `NSUserInterfaceItemIdentifier`
/// tagging through a tiny `NSViewRepresentable` accessor (zero `NSStringFromClass` checks and zero
/// 20–25 ms sleep-polling loops).
@MainActor
public final class WindowRegistry {
    public static let shared = WindowRegistry()

    private final class WeakWindowBox {
        weak var window: NSWindow?
        init(_ window: NSWindow) {
            self.window = window
        }
    }

    private var windowsByRole: [ForgeCueWindowRole: WeakWindowBox] = [:]
    private var pendingWaiters: [ForgeCueWindowRole: [UUID: CheckedContinuation<NSWindow?, Never>]] = [:]
    private var liveRegularWindowNumbers: Set<Int> = []

    /// Optional hook invoked whenever a window registers so app lifecycle policy can sync immediately.
    public var onWindowRegistered: (@MainActor (NSWindow, ForgeCueWindowRole) -> Void)?

    public init() {}

    public var hasAnyRegisteredWindow: Bool {
        pruneDeallocatedWindows()
        return !windowsByRole.isEmpty
    }

    public func register(_ window: NSWindow, as role: ForgeCueWindowRole) {
        if window.identifier != role.identifier {
            window.identifier = role.identifier
        }
        windowsByRole[role] = WeakWindowBox(window)
        if role.isRegularAppWindow && (window.isVisible || window.isMiniaturized) {
            liveRegularWindowNumbers.insert(window.windowNumber)
        }
        resolveWaiters(for: role, with: window)
        onWindowRegistered?(window, role)
    }

    public func unregister(_ window: NSWindow, role: ForgeCueWindowRole? = nil) {
        liveRegularWindowNumbers.remove(window.windowNumber)
        if let role {
            if windowsByRole[role]?.window === window || windowsByRole[role]?.window == nil {
                windowsByRole.removeValue(forKey: role)
            }
        } else {
            for (registeredRole, box) in windowsByRole where box.window === window || box.window == nil {
                windowsByRole.removeValue(forKey: registeredRole)
            }
        }
    }

    public func window(for role: ForgeCueWindowRole) -> NSWindow? {
        if let box = windowsByRole[role] {
            if let win = box.window {
                return win
            }
            windowsByRole.removeValue(forKey: role)
        }
        if self === Self.shared,
           let app = NSApp,
           let match = app.windows.first(where: {
               $0.identifier == role.identifier && ($0.isVisible || $0.isMiniaturized)
           })
        {
            windowsByRole[role] = WeakWindowBox(match)
            return match
        }
        return nil
    }

    public func role(for window: NSWindow) -> ForgeCueWindowRole? {
        if let raw = window.identifier?.rawValue,
           let exact = ForgeCueWindowRole(rawValue: raw)
        {
            return exact
        }
        for (registeredRole, box) in windowsByRole where box.window === window {
            return registeredRole
        }
        return nil
    }

    public func markRegularWindowLive(_ window: NSWindow) {
        guard role(for: window)?.isRegularAppWindow == true else { return }
        liveRegularWindowNumbers.insert(window.windowNumber)
    }

    public func markWindowClosed(_ window: NSWindow) {
        liveRegularWindowNumbers.remove(window.windowNumber)
        unregister(window)
    }

    public func markWindowOrderedOut(_ window: NSWindow) {
        liveRegularWindowNumbers.remove(window.windowNumber)
    }

    public func isLiveRegularAppWindow(_ window: NSWindow) -> Bool {
        guard role(for: window)?.isRegularAppWindow == true else { return false }
        if window.isVisible || window.isMiniaturized {
            return true
        }
        // When the user hides ForgeCue (`⌘H`), AppKit sets `isVisible = false` on all windows;
        // preserve `.regular` policy so the Dock icon and `⌘Tab` entry remain intact (`windows.md`).
        if NSApp?.isHidden == true && liveRegularWindowNumbers.contains(window.windowNumber) {
            return true
        }
        return false
    }

    public var hasLiveRegularAppWindow: Bool {
        for role in [ForgeCueWindowRole.main, .settings] {
            if let win = window(for: role), isLiveRegularAppWindow(win) {
                return true
            }
        }
        return false
    }

    public func dismissPopover() {
        if let popover = window(for: .popover), popover.isVisible {
            popover.orderOut(nil)
        }
    }

    /// Deterministically awaits the registration of `role`'s `NSWindow`: returns immediately if
    /// already tracked, or resumes the instant the view attaches to its window (no sleep-polling).
    public func awaitWindow(
        for role: ForgeCueWindowRole,
        timeout: Duration = .milliseconds(600)
    ) async -> NSWindow? {
        if let existing = window(for: role) {
            return existing
        }
        let waiterId = UUID()
        return await withTaskCancellationHandler {
            await withCheckedContinuation { continuation in
                if let existing = self.window(for: role) {
                    continuation.resume(returning: existing)
                    return
                }
                self.pendingWaiters[role, default: [:]][waiterId] = continuation

                Task { @MainActor [weak self] in
                    try? await Task.sleep(for: timeout)
                    self?.completeWaiter(for: role, id: waiterId, with: nil)
                }
            }
        } onCancel: {
            Task { @MainActor [weak self] in
                self?.completeWaiter(for: role, id: waiterId, with: nil)
            }
        }
    }

    /// Brings the target scene window to front once registered, unhiding/deminiaturizing as needed.
    public func bringToFront(role: ForgeCueWindowRole, timeout: Duration = .milliseconds(600)) async {
        if NSApp?.isHidden == true {
            NSApp?.unhide(nil)
        }
        guard let win = await awaitWindow(for: role, timeout: timeout) else {
            NSApp?.activate()
            return
        }
        if win.isMiniaturized {
            win.deminiaturize(nil)
        }
        NSApp?.activate()
        win.makeKeyAndOrderFront(nil)
        if let sheet = win.attachedSheet {
            sheet.makeKeyAndOrderFront(nil)
        }
        if role.isRegularAppWindow {
            liveRegularWindowNumbers.insert(win.windowNumber)
        }
    }

    private func resolveWaiters(for role: ForgeCueWindowRole, with window: NSWindow) {
        guard let waiters = pendingWaiters.removeValue(forKey: role) else { return }
        for continuation in waiters.values {
            continuation.resume(returning: window)
        }
    }

    private func completeWaiter(for role: ForgeCueWindowRole, id: UUID, with window: NSWindow?) {
        guard let continuation = pendingWaiters[role]?.removeValue(forKey: id) else { return }
        if pendingWaiters[role]?.isEmpty == true {
            pendingWaiters.removeValue(forKey: role)
        }
        continuation.resume(returning: window)
    }

    private func pruneDeallocatedWindows() {
        for (role, box) in windowsByRole where box.window == nil {
            windowsByRole.removeValue(forKey: role)
        }
    }
}

private struct ForgeCueWindowAccessor: NSViewRepresentable {
    let role: ForgeCueWindowRole
    let registry: WindowRegistry

    func makeNSView(context: Context) -> AccessorNSView {
        let view = AccessorNSView()
        view.role = role
        view.registry = registry
        return view
    }

    func updateNSView(_ nsView: AccessorNSView, context: Context) {
        nsView.role = role
        nsView.registry = registry
        nsView.syncRegistration()
    }

    final class AccessorNSView: NSView {
        var role: ForgeCueWindowRole = .main
        weak var registry: WindowRegistry?
        private weak var trackedWindow: NSWindow?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            syncRegistration()
        }

        func syncRegistration() {
            if let previous = trackedWindow, previous !== window {
                registry?.unregister(previous, role: role)
                trackedWindow = nil
            }
            if let current = window {
                trackedWindow = current
                registry?.register(current, as: role)
            }
        }
    }
}

public extension View {
    /// Registers the hosting `NSWindow` with `WindowRegistry` under an explicit
    /// `NSUserInterfaceItemIdentifier` (`forgecue.main`, `forgecue.settings`, `forgecue.popover`).
    func registerForgeCueWindow(
        _ role: ForgeCueWindowRole,
        in registry: WindowRegistry = .shared
    ) -> some View {
        background(
            ForgeCueWindowAccessor(role: role, registry: registry)
                .frame(width: 0, height: 0)
                .accessibilityHidden(true)
        )
    }
}
