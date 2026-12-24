import AppKit
import SwiftUI

/// Resizable native macOS Main Inbox window hosting the 3-column `NavigationSplitView`.
///
/// Honors `windows.md › Desktop (macOS)` and `designing-for-macos.md`:
/// - Standard macOS window frame, unified toolbar, resizing, Full Screen support,
///   and persistent frame autosave (`ForgeCueMainInboxWindow`).
@MainActor
public final class MainWindowController: NSObject, NSWindowDelegate {
    private let store: AppStore
    private var window: NSWindow?
    private let onVisibilityChanged: () -> Void

    public init(store: AppStore, onVisibilityChanged: @escaping () -> Void) {
        self.store = store
        self.onVisibilityChanged = onVisibilityChanged
        super.init()
    }

    public var isVisible: Bool {
        window?.isVisible == true
    }

    public func show() {
        let win = ensureWindow()
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        onVisibilityChanged()
        store.handleSurfaceFocused()
    }

    public func close() {
        window?.close()
    }

    private func ensureWindow() -> NSWindow {
        if let existing = window {
            return existing
        }
        let hosting = NSHostingController(rootView: MainInboxWindowView(store: store))
        let win = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 960, height: 620),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        win.contentViewController = hosting
        win.minSize = NSSize(width: 760, height: 480)
        win.toolbarStyle = .unified
        win.isReleasedWhenClosed = false
        win.setFrameAutosaveName("ForgeCueMainInboxWindow")
        win.collectionBehavior.insert(.fullScreenPrimary)
        win.delegate = self
        if !win.setFrameUsingName("ForgeCueMainInboxWindow") {
            win.center()
        }
        self.window = win
        return win
    }

    public func windowWillClose(_ notification: Notification) {
        DispatchQueue.main.async { [weak self] in
            self?.onVisibilityChanged()
        }
    }
}
