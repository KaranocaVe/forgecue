import AppKit
import SwiftUI

/// Native AppKit `NSStatusItem` + floating `NSPanel` controller.
///
/// Why `NSPanel` instead of `MenuBarExtra` alone:
/// - Reliable positioning across multiple displays, Spaces, fullscreen apps, and auto-hidden menu bars
/// - Explicit `keepWindowOnBlur` support (click outside dismiss vs pinned)
/// - Crisp right-click status item context menu + Escape-to-dismiss + full keyboard focus
@MainActor
public final class MenuBarController: NSObject, NSWindowDelegate {
    private let model: AppModel
    private let statusItem: NSStatusItem
    private let panel: FloatingMenuBarPanel
    private var globalClickMonitor: Any?
    private var localKeyMonitor: Any?

    public init(model: AppModel) {
        self.model = model
        self.statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)

        let hosting = NSHostingController(rootView: RootShellView(model: model))
        self.panel = FloatingMenuBarPanel(
            contentRect: NSRect(x: 0, y: 0, width: 520, height: 480),
            styleMask: [.titled, .fullSizeContentView, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        super.init()

        panel.contentViewController = hosting
        panel.titleVisibility = .hidden
        panel.titlebarAppearsTransparent = true
        panel.isMovable = false
        panel.hasShadow = true
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.delegate = self

        if let button = statusItem.button {
            button.target = self
            button.action = #selector(handleStatusItemClick(_:))
            button.sendAction(on: [.leftMouseUp, .rightMouseUp])
            button.setAccessibilityLabel("ForgeCue")
        }

        model.attachMenuBarCallbacks(
            onMenuBarUpdate: { [weak self] pres in
                self?.applyStatusPresentation(pres)
            },
            onTogglePopover: { [weak self] in
                self?.togglePanel()
            },
            onShowPopover: { [weak self] in
                self?.showPanel()
            }
        )

        installEventMonitors()
    }

    public func cleanup() {
        if let m = globalClickMonitor {
            NSEvent.removeMonitor(m)
            globalClickMonitor = nil
        }
        if let m = localKeyMonitor {
            NSEvent.removeMonitor(m)
            localKeyMonitor = nil
        }
        panel.close()
        NSStatusBar.system.removeStatusItem(statusItem)
    }

    private func applyStatusPresentation(_ pres: PresentationMapping.MenuBarPresentation) {
        guard let button = statusItem.button else { return }
        let appearancePref = model.config.platform.trayIconAppearance.lowercased()
        if let img = NSImage(systemSymbolName: pres.symbolName, accessibilityDescription: "ForgeCue") {
            let forceColor: NSColor?
            if pres.isActiveAccent {
                forceColor = .systemGreen
            } else if appearancePref == "light" {
                forceColor = .white
            } else if appearancePref == "dark" {
                forceColor = .black
            } else {
                forceColor = nil
            }
            img.isTemplate = (forceColor == nil)
            button.image = img
            button.contentTintColor = forceColor
        }
        button.title = pres.titleText.isEmpty ? "" : " \(pres.titleText)"
    }

    @objc private func handleStatusItemClick(_ sender: AnyObject?) {
        guard let event = NSApp.currentEvent else {
            togglePanel()
            return
        }
        if event.type == .rightMouseUp || event.modifierFlags.contains(.control) {
            showContextMenu()
        } else {
            togglePanel()
        }
    }

    public func togglePanel() {
        if panel.isVisible {
            hidePanel()
        } else {
            showPanel()
        }
    }

    public func showPanel() {
        positionPanelUnderStatusItem()
        panel.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        model.handleWindowFocused()
    }

    public func hidePanel() {
        panel.orderOut(nil)
    }

    private func positionPanelUnderStatusItem() {
        let panelSize = panel.frame.size
        if let button = statusItem.button, let btnWindow = button.window {
            let btnFrame = btnWindow.convertToScreen(button.convert(button.bounds, to: nil))
            let screen = btnWindow.screen ?? NSScreen.main
            let visible = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
            var x = btnFrame.midX - panelSize.width / 2
            x = max(visible.minX + 8, min(x, visible.maxX - panelSize.width - 8))
            let y = btnFrame.minY - panelSize.height - 6
            panel.setFrameOrigin(NSPoint(x: x, y: max(visible.minY + 8, y)))
        } else {
            panel.center()
        }
    }

    private func showContextMenu() {
        let lang = model.effectiveLanguage
        let menu = NSMenu()
        menu.addItem(withTitle: panel.isVisible ? "Hide ForgeCue" : "Show ForgeCue", action: #selector(menuToggle), keyEquivalent: "")
            .target = self
        menu.addItem(withTitle: L10n.t("nav.refresh", language: lang), action: #selector(menuRefresh), keyEquivalent: "r")
            .target = self
        menu.addItem(withTitle: L10n.t("nav.settings", language: lang), action: #selector(menuSettings), keyEquivalent: ",")
            .target = self
        menu.addItem(.separator())
        menu.addItem(withTitle: L10n.t("nav.quit", language: lang), action: #selector(menuQuit), keyEquivalent: "q")
            .target = self

        statusItem.menu = menu
        statusItem.button?.performClick(nil)
        statusItem.menu = nil
    }

    @objc private func menuToggle() { togglePanel() }
    @objc private func menuRefresh() { Task { await model.refreshNow(force: true) } }
    @objc private func menuSettings() {
        model.route = .settings
        showPanel()
    }
    @objc private func menuQuit() { NSApp.terminate(nil) }

    public func windowDidResignKey(_ notification: Notification) {
        if !model.config.platform.keepWindowOnBlur {
            hidePanel()
        }
    }

    private func installEventMonitors() {
        globalClickMonitor = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown]) { [weak self] _ in
            Task { @MainActor [weak self] in
                guard let self, self.panel.isVisible, !self.model.config.platform.keepWindowOnBlur else { return }
                self.hidePanel()
            }
        }

        localKeyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.panel.isVisible else { return event }
            if event.keyCode == 53 { // Escape
                if self.model.route != .inbox {
                    self.model.route = .inbox
                } else {
                    self.hidePanel()
                }
                return nil
            }
            // Cmd+C copies the hovered notification's shareable link when not editing text
            let mods = event.modifierFlags.intersection([.command, .control, .option])
            if mods == [.command],
               !(self.panel.firstResponder is NSTextView),
               event.charactersIgnoringModifiers?.lowercased() == "c",
               self.model.hoveredNotification != nil
            {
                self.model.copyHoveredNotificationLink()
                return nil
            }
            // Ignore single-key navigation when typing into a text input or holding modifiers
            if mods.isEmpty,
               !(self.panel.firstResponder is NSTextView),
               let ch = event.charactersIgnoringModifiers?.lowercased().first
            {
                if "hnwfiprsaq".contains(ch) {
                    self.model.handleKeyboardShortcut(ch)
                    return nil
                }
            }
            return event
        }
    }
}

private final class FloatingMenuBarPanel: NSPanel {
    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }
}
