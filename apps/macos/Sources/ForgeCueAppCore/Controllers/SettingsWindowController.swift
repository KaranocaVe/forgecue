import AppKit
import SwiftUI

/// Authentic macOS Settings window built strictly per `settings.md › Desktop (macOS)`:
/// - Noncustomizable fixed `.preference` `NSToolbar` with active pane selection.
/// - Minimize and zoom/maximize window buttons dimmed (`styleMask: [.titled, .closable]`).
/// - Window title dynamically updates to the currently visible pane.
/// - Remembers and restores the most recently viewed pane across launches.
@MainActor
public final class SettingsWindowController: NSObject, NSWindowDelegate, NSToolbarDelegate {
    private static let lastPaneDefaultsKey = "ForgeCueLastSettingsPane"
    private static let toolbarIdentifier = NSToolbar.Identifier("ForgeCueSettingsToolbar")

    private let store: AppStore
    private let onVisibilityChanged: () -> Void
    private var window: NSWindow?
    private var toolbar: NSToolbar?
    public private(set) var activePane: SettingsPane

    public init(store: AppStore, onVisibilityChanged: @escaping () -> Void) {
        self.store = store
        self.onVisibilityChanged = onVisibilityChanged
        let savedRaw = UserDefaults.standard.string(forKey: Self.lastPaneDefaultsKey)
        self.activePane = savedRaw.flatMap(SettingsPane.init(rawValue:)) ?? .general
        super.init()
    }

    public var isVisible: Bool {
        window?.isVisible == true
    }

    public func show(pane: SettingsPane? = nil) {
        if let pane {
            activePane = pane
            UserDefaults.standard.set(pane.rawValue, forKey: Self.lastPaneDefaultsKey)
        }
        let win = ensureWindow()
        applyActivePane(to: win, animate: false)
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        onVisibilityChanged()
    }

    public func refreshLocalizedTitles() {
        guard let win = window, let tb = toolbar else { return }
        let lang = store.effectiveLanguage
        win.title = activePane.title(language: lang)
        for item in tb.items {
            if let pane = SettingsPane(rawValue: item.itemIdentifier.rawValue) {
                item.label = pane.title(language: lang)
            }
        }
    }

    public func close() {
        window?.close()
    }

    private func ensureWindow() -> NSWindow {
        if let existing = window {
            return existing
        }

        // Dim minimize and maximize buttons (`settings.md › Desktop (macOS)`)
        let win = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 580, height: 500),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: false
        )
        win.isReleasedWhenClosed = false
        win.toolbarStyle = .preference
        win.delegate = self

        let tb = NSToolbar(identifier: Self.toolbarIdentifier)
        tb.delegate = self
        tb.allowsUserCustomization = false
        tb.autosavesConfiguration = false
        tb.displayMode = .iconAndLabel
        tb.selectedItemIdentifier = NSToolbarItem.Identifier(activePane.rawValue)
        win.toolbar = tb

        win.center()
        self.toolbar = tb
        self.window = win
        return win
    }

    private func applyActivePane(to win: NSWindow, animate: Bool) {
        let lang = store.effectiveLanguage
        win.title = activePane.title(language: lang)
        toolbar?.selectedItemIdentifier = NSToolbarItem.Identifier(activePane.rawValue)

        let hosting = NSHostingController(
            rootView: SettingsRootView(store: store, activePane: activePane)
        )
        let targetSize = hosting.view.fittingSize
        win.contentViewController = hosting

        var newFrame = win.frameRect(forContentRect: NSRect(origin: .zero, size: targetSize))
        newFrame.origin.x = win.frame.origin.x
        newFrame.origin.y = win.frame.maxY - newFrame.height

        let shouldAnimate = animate && !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        win.setFrame(newFrame, display: true, animate: shouldAnimate)
    }

    @objc private func selectToolbarPane(_ sender: NSToolbarItem) {
        guard let pane = SettingsPane(rawValue: sender.itemIdentifier.rawValue),
              pane != activePane,
              let win = window
        else { return }
        activePane = pane
        UserDefaults.standard.set(pane.rawValue, forKey: Self.lastPaneDefaultsKey)
        applyActivePane(to: win, animate: true)
    }

    // MARK: - NSToolbarDelegate

    public func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        SettingsPane.allCases.map { NSToolbarItem.Identifier($0.rawValue) }
    }

    public func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar)
    }

    public func toolbarSelectableItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar)
    }

    public func toolbar(
        _ toolbar: NSToolbar,
        itemForItemIdentifier itemIdentifier: NSToolbarItem.Identifier,
        willBeInsertedIntoToolbar flag: Bool
    ) -> NSToolbarItem? {
        guard let pane = SettingsPane(rawValue: itemIdentifier.rawValue) else { return nil }
        let item = NSToolbarItem(itemIdentifier: itemIdentifier)
        item.label = pane.title(language: store.effectiveLanguage)
        item.image = NSImage(systemSymbolName: pane.symbolName, accessibilityDescription: item.label)
        item.target = self
        item.action = #selector(selectToolbarPane(_:))
        return item
    }

    // MARK: - NSWindowDelegate

    public func windowWillClose(_ notification: Notification) {
        DispatchQueue.main.async { [weak self] in
            self?.onVisibilityChanged()
        }
    }
}
