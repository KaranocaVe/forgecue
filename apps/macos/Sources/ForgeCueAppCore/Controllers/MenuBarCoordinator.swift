import AppKit
import SwiftUI

/// Native AppKit `NSStatusItem` + detachable `NSPopover` controller.
///
/// Strictly follows Apple HIG (`the-menu-bar.md › Menu bar extras`, `popovers.md › Desktop (macOS)`):
/// - Real `NSPopover` with system arrow anchored directly to the menu bar extra icon.
/// - Supports detaching into a clean floating `NSPanel` when dragged away from the menu bar.
/// - Right-click / Control-click opens a standard native `NSMenu`.
/// - Uses template SF Symbols in the 24 pt menu bar so macOS automatically adapts to
///   light/dark wallpapers, menu bar tinting, and selected state.
@MainActor
public final class MenuBarCoordinator: NSObject, NSPopoverDelegate {
    private let store: AppStore
    private let statusItem: NSStatusItem
    private let popover: NSPopover
    private var detachedPanel: NSPanel?
    private var localKeyMonitor: Any?

    public init(store: AppStore) {
        self.store = store
        self.statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        self.popover = NSPopover()
        super.init()

        popover.contentViewController = NSHostingController(rootView: MenuBarPopoverView(store: store))
        popover.contentSize = NSSize(width: 420, height: 540)
        popover.animates = true
        popover.delegate = self
        syncPopoverBehavior()

        if let button = statusItem.button {
            button.target = self
            button.action = #selector(handleStatusItemClick(_:))
            button.sendAction(on: [.leftMouseUp, .rightMouseUp])
            button.setAccessibilityLabel("ForgeCue")
        }

        applyStatusPresentation(store.menuBarPresentation)
        installKeyboardMonitor()
    }

    public func cleanup() {
        if let monitor = localKeyMonitor {
            NSEvent.removeMonitor(monitor)
            localKeyMonitor = nil
        }
        popover.performClose(nil)
        detachedPanel?.close()
        detachedPanel = nil
        NSStatusBar.system.removeStatusItem(statusItem)
    }

    public func applyStatusPresentation(_ pres: PresentationMapping.MenuBarPresentation) {
        syncPopoverBehavior()
        guard let button = statusItem.button else { return }
        if let img = NSImage(systemSymbolName: pres.symbolName, accessibilityDescription: pres.accessibilityDescription) {
            if pres.hasUnreadAccent {
                img.isTemplate = false
                let config = NSImage.SymbolConfiguration(paletteColors: [.controlAccentColor, .labelColor])
                button.image = img.withSymbolConfiguration(config) ?? img
            } else {
                img.isTemplate = true
                button.image = img
            }
        }
        button.title = pres.titleText.isEmpty ? "" : " \(pres.titleText)"
        button.setAccessibilityLabel(pres.accessibilityDescription)
    }

    public func togglePopover() {
        if popover.isShown {
            closePopover()
        } else {
            showPopover()
        }
    }

    public func showPopover() {
        syncPopoverBehavior()
        guard let button = statusItem.button else { return }
        popover.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
        popover.contentViewController?.view.window?.makeKey()
        NSApp.activate(ignoringOtherApps: true)
        store.handleSurfaceFocused()
    }

    public func closePopover() {
        popover.performClose(nil)
    }

    private func syncPopoverBehavior() {
        popover.behavior = store.config.platform.keepWindowOnBlur ? .applicationDefined : .transient
    }

    @objc private func handleStatusItemClick(_ sender: AnyObject?) {
        let isSecondary = NSEvent.modifierFlags.contains(.control)
            || NSApp.currentEvent?.type == .rightMouseUp
        if isSecondary {
            showContextMenu()
        } else {
            togglePopover()
        }
    }

    private func showContextMenu() {
        let lang = store.effectiveLanguage
        let menu = NSMenu()

        let openWindow = NSMenuItem(
            title: L10n.t("action.open_window", language: lang),
            action: #selector(menuOpenMainWindow),
            keyEquivalent: "1"
        )
        openWindow.target = self
        menu.addItem(openWindow)

        let refresh = NSMenuItem(
            title: L10n.t("action.refresh", language: lang),
            action: #selector(menuRefresh),
            keyEquivalent: "r"
        )
        refresh.target = self
        refresh.isEnabled = !store.snapshot.accounts.isEmpty && !store.syncProgress.inProgress
        menu.addItem(refresh)

        let markAll = NSMenuItem(
            title: L10n.t("action.mark_all_read", language: lang),
            action: #selector(menuMarkAllRead),
            keyEquivalent: "m"
        )
        markAll.keyEquivalentModifierMask = [.command, .shift]
        markAll.target = self
        markAll.isEnabled = store.snapshot.unreadCount > 0
        menu.addItem(markAll)

        menu.addItem(.separator())

        let settings = NSMenuItem(
            title: L10n.t("menu.settings", language: lang),
            action: #selector(menuOpenSettings),
            keyEquivalent: ","
        )
        settings.target = self
        menu.addItem(settings)

        let about = NSMenuItem(
            title: L10n.t("menu.about", language: lang),
            action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)),
            keyEquivalent: ""
        )
        menu.addItem(about)

        menu.addItem(.separator())

        let quit = NSMenuItem(
            title: L10n.t("menu.quit", language: lang),
            action: #selector(NSApplication.terminate(_:)),
            keyEquivalent: "q"
        )
        menu.addItem(quit)

        statusItem.menu = menu
        statusItem.button?.performClick(nil)
        statusItem.menu = nil
    }

    @objc private func menuOpenMainWindow() {
        closePopover()
        store.onOpenMainWindow?()
    }

    @objc private func menuRefresh() {
        Task { await store.refreshNow(force: true) }
    }

    @objc private func menuMarkAllRead() {
        Task { await store.markAllRead() }
    }

    @objc private func menuOpenSettings() {
        closePopover()
        store.onOpenSettings?(nil)
    }

    // MARK: - NSPopoverDelegate (Detachable Popover per `popovers.md › Desktop (macOS)`)

    public func popoverShouldDetach(_ popover: NSPopover) -> Bool {
        true
    }

    public func detachableWindow(for popover: NSPopover) -> NSWindow? {
        if let existing = detachedPanel {
            return existing
        }
        let panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 420, height: 540),
            styleMask: [.titled, .closable, .resizable, .utilityWindow],
            backing: .buffered,
            defer: false
        )
        panel.title = L10n.t("nav.inbox", language: store.effectiveLanguage)
        panel.minSize = NSSize(width: 360, height: 400)
        panel.isReleasedWhenClosed = false
        panel.level = .floating
        panel.contentViewController = NSHostingController(rootView: MenuBarPopoverView(store: store))
        self.detachedPanel = panel
        return panel
    }

    // MARK: - Standard Command Shortcuts while Popover is Key

    private func installKeyboardMonitor() {
        localKeyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.popover.isShown else { return event }
            guard event.window === self.popover.contentViewController?.view.window else { return event }

            let mods = event.modifierFlags.intersection([.command, .option, .control, .shift])
            if event.keyCode == 53 { // Escape closes popover cleanly
                self.closePopover()
                return nil
            }
            guard let key = event.charactersIgnoringModifiers?.lowercased() else { return event }
            if mods == [.command] {
                switch key {
                case "f":
                    self.store.focusSearchField()
                    return nil
                case "r":
                    Task { await self.store.refreshNow(force: true) }
                    return nil
                case ",":
                    self.closePopover()
                    self.store.onOpenSettings?(nil)
                    return nil
                case "1":
                    self.closePopover()
                    self.store.onOpenMainWindow?()
                    return nil
                case "w":
                    self.closePopover()
                    return nil
                default:
                    break
                }
            }
            return event
        }
    }
}
