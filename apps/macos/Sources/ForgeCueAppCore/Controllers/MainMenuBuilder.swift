import AppKit
import Foundation

/// Builds and maintains the complete native macOS Main Menu Bar strictly per Apple HIG
/// (`the-menu-bar.md`, `keyboards.md`):
/// - Standard order: ForgeCue, File, Edit, View, Notification, Window, Help.
/// - Every toolbar & contextual command is reachable via the menu bar with standard shortcuts.
/// - Unavailable items are disabled rather than hidden (`the-menu-bar.md › Best practices`).
@MainActor
public final class MainMenuBuilder: NSObject, NSMenuItemValidation {
    private let store: AppStore
    private var installedLanguage: AppLanguage?

    public init(store: AppStore) {
        self.store = store
        super.init()
    }

    public func refreshLanguageIfNeeded() {
        guard installedLanguage != store.effectiveLanguage else { return }
        installMainMenu()
    }

    public func installMainMenu() {
        let lang = store.effectiveLanguage
        installedLanguage = lang
        let mainMenu = NSMenu(title: "MainMenu")

        // 1. App Menu (ForgeCue)
        let appMenuItem = NSMenuItem()
        let appMenu = NSMenu(title: "ForgeCue")
        appMenu.addItem(withTitle: L10n.t("menu.about", language: lang), action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        appMenu.addItem(.separator())
        let settingsItem = NSMenuItem(title: L10n.t("menu.settings", language: lang), action: #selector(openSettings(_:)), keyEquivalent: ",")
        settingsItem.target = self
        appMenu.addItem(settingsItem)
        appMenu.addItem(.separator())
        let servicesItem = NSMenuItem(title: L10n.t("menu.services", language: lang), action: nil, keyEquivalent: "")
        let servicesMenu = NSMenu(title: "Services")
        servicesItem.submenu = servicesMenu
        NSApp.servicesMenu = servicesMenu
        appMenu.addItem(servicesItem)
        appMenu.addItem(.separator())
        appMenu.addItem(withTitle: L10n.t("menu.hide_app", language: lang), action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        let hideOthers = NSMenuItem(title: L10n.t("menu.hide_others", language: lang), action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h")
        hideOthers.keyEquivalentModifierMask = [.command, .option]
        appMenu.addItem(hideOthers)
        appMenu.addItem(withTitle: L10n.t("menu.show_all", language: lang), action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        appMenu.addItem(.separator())
        appMenu.addItem(withTitle: L10n.t("menu.quit", language: lang), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appMenuItem.submenu = appMenu
        mainMenu.addItem(appMenuItem)

        // 2. File Menu
        let fileMenuItem = NSMenuItem()
        let fileMenu = NSMenu(title: L10n.t("menu.file", language: lang))
        let openInbox = NSMenuItem(title: L10n.t("action.open_window", language: lang), action: #selector(openMainWindow(_:)), keyEquivalent: "1")
        openInbox.target = self
        fileMenu.addItem(openInbox)

        let addAccount = NSMenuItem(title: L10n.t("accounts.add_button", language: lang), action: #selector(addAccount(_:)), keyEquivalent: "n")
        addAccount.keyEquivalentModifierMask = [.command, .shift]
        addAccount.target = self
        fileMenu.addItem(addAccount)

        fileMenu.addItem(.separator())
        fileMenu.addItem(withTitle: L10n.t("menu.close_window", language: lang), action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        fileMenuItem.submenu = fileMenu
        mainMenu.addItem(fileMenuItem)

        // 3. Edit Menu (standard responder chain so text fields always support Cut/Copy/Paste/Undo/Select All)
        let editMenuItem = NSMenuItem()
        let editMenu = NSMenu(title: L10n.t("menu.edit", language: lang))
        editMenu.addItem(withTitle: L10n.t("menu.undo", language: lang), action: Selector(("undo:")), keyEquivalent: "z")
        let redo = NSMenuItem(title: L10n.t("menu.redo", language: lang), action: Selector(("redo:")), keyEquivalent: "Z")
        redo.keyEquivalentModifierMask = [.command, .shift]
        editMenu.addItem(redo)
        editMenu.addItem(.separator())
        editMenu.addItem(withTitle: L10n.t("menu.cut", language: lang), action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        editMenu.addItem(withTitle: L10n.t("menu.copy", language: lang), action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        editMenu.addItem(withTitle: L10n.t("menu.paste", language: lang), action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        editMenu.addItem(withTitle: L10n.t("menu.delete", language: lang), action: #selector(NSText.delete(_:)), keyEquivalent: "")
        editMenu.addItem(withTitle: L10n.t("menu.select_all", language: lang), action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        editMenu.addItem(.separator())
        let findItem = NSMenuItem(title: L10n.t("menu.find", language: lang), action: #selector(focusSearch(_:)), keyEquivalent: "f")
        findItem.target = self
        editMenu.addItem(findItem)
        editMenuItem.submenu = editMenu
        mainMenu.addItem(editMenuItem)

        // 4. View Menu
        let viewMenuItem = NSMenuItem()
        let viewMenu = NSMenu(title: L10n.t("menu.view", language: lang))

        let refreshItem = NSMenuItem(title: L10n.t("action.refresh", language: lang), action: #selector(refreshNow(_:)), keyEquivalent: "r")
        refreshItem.target = self
        viewMenu.addItem(refreshItem)
        viewMenu.addItem(.separator())

        let groupRepo = NSMenuItem(title: L10n.t("menu.group_by_repo", language: lang), action: #selector(groupByRepository(_:)), keyEquivalent: "")
        groupRepo.target = self
        viewMenu.addItem(groupRepo)

        let groupDate = NSMenuItem(title: L10n.t("menu.group_by_date", language: lang), action: #selector(groupByDate(_:)), keyEquivalent: "")
        groupDate.target = self
        viewMenu.addItem(groupDate)
        viewMenu.addItem(.separator())

        let participating = NSMenuItem(title: L10n.t("menu.participating_only", language: lang), action: #selector(toggleParticipating(_:)), keyEquivalent: "p")
        participating.keyEquivalentModifierMask = [.command, .shift]
        participating.target = self
        viewMenu.addItem(participating)

        let clearFilters = NSMenuItem(title: L10n.t("filters.clear_all", language: lang), action: #selector(clearAllFilters(_:)), keyEquivalent: "x")
        clearFilters.keyEquivalentModifierMask = [.command, .option]
        clearFilters.target = self
        viewMenu.addItem(clearFilters)

        viewMenu.addItem(.separator())
        viewMenu.addItem(withTitle: L10n.t("menu.full_screen", language: lang), action: #selector(NSWindow.toggleFullScreen(_:)), keyEquivalent: "f")
        viewMenu.items.last?.keyEquivalentModifierMask = [.command, .control]
        viewMenuItem.submenu = viewMenu
        mainMenu.addItem(viewMenuItem)

        // 5. Notification Menu (app-specific menu placed between View and Window per `the-menu-bar.md`)
        let notifMenuItem = NSMenuItem()
        let notifMenu = NSMenu(title: L10n.t("menu.notification", language: lang))

        let openItem = NSMenuItem(title: L10n.t("action.open_in_browser", language: lang), action: #selector(openSelected(_:)), keyEquivalent: "\r")
        openItem.target = self
        notifMenu.addItem(openItem)

        let copyLink = NSMenuItem(title: L10n.t("action.copy_link", language: lang), action: #selector(copySelectedLink(_:)), keyEquivalent: "c")
        copyLink.keyEquivalentModifierMask = [.command, .shift]
        copyLink.target = self
        notifMenu.addItem(copyLink)
        notifMenu.addItem(.separator())

        let markRead = NSMenuItem(title: L10n.t("action.mark_read", language: lang), action: #selector(markSelectedRead(_:)), keyEquivalent: "e")
        markRead.target = self
        notifMenu.addItem(markRead)

        let markDone = NSMenuItem(title: L10n.t("action.mark_done", language: lang), action: #selector(markSelectedDone(_:)), keyEquivalent: "d")
        markDone.target = self
        notifMenu.addItem(markDone)

        let unsub = NSMenuItem(title: L10n.t("action.unsubscribe", language: lang), action: #selector(unsubscribeSelected(_:)), keyEquivalent: "u")
        unsub.keyEquivalentModifierMask = [.command, .shift]
        unsub.target = self
        notifMenu.addItem(unsub)
        notifMenu.addItem(.separator())

        let markAll = NSMenuItem(title: L10n.t("action.mark_all_read", language: lang), action: #selector(markAllRead(_:)), keyEquivalent: "m")
        markAll.keyEquivalentModifierMask = [.command, .shift]
        markAll.target = self
        notifMenu.addItem(markAll)
        notifMenuItem.submenu = notifMenu
        mainMenu.addItem(notifMenuItem)

        // 6. Window Menu
        let windowMenuItem = NSMenuItem()
        let windowMenu = NSMenu(title: L10n.t("menu.window", language: lang))
        windowMenu.addItem(withTitle: L10n.t("menu.minimize", language: lang), action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windowMenu.addItem(withTitle: L10n.t("menu.zoom", language: lang), action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        windowMenu.addItem(.separator())
        windowMenu.addItem(withTitle: L10n.t("menu.bring_all_front", language: lang), action: #selector(NSApplication.arrangeInFront(_:)), keyEquivalent: "")
        windowMenuItem.submenu = windowMenu
        NSApp.windowsMenu = windowMenu
        mainMenu.addItem(windowMenuItem)

        // 7. Help Menu
        let helpMenuItem = NSMenuItem()
        let helpMenu = NSMenu(title: L10n.t("menu.help", language: lang))
        let repoLink = NSMenuItem(title: L10n.t("menu.github_repo", language: lang), action: #selector(openGitHubRepo(_:)), keyEquivalent: "")
        repoLink.target = self
        helpMenu.addItem(repoLink)
        let issueLink = NSMenuItem(title: L10n.t("menu.report_issue", language: lang), action: #selector(openIssueTracker(_:)), keyEquivalent: "")
        issueLink.target = self
        helpMenu.addItem(issueLink)
        helpMenuItem.submenu = helpMenu
        NSApp.helpMenu = helpMenu
        mainMenu.addItem(helpMenuItem)

        NSApp.mainMenu = mainMenu
    }

    // MARK: - NSMenuItemValidation

    public func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        switch menuItem.action {
        case #selector(refreshNow(_:)):
            return !store.snapshot.accounts.isEmpty && !store.syncProgress.inProgress
        case #selector(groupByRepository(_:)):
            menuItem.state = store.config.ui.groupBy == "REPOSITORY" ? .on : .off
            return !store.snapshot.configStatus.readOnly
        case #selector(groupByDate(_:)):
            menuItem.state = store.config.ui.groupBy == "DATE" ? .on : .off
            return !store.snapshot.configStatus.readOnly
        case #selector(toggleParticipating(_:)):
            menuItem.state = store.config.settings.participating ? .on : .off
            return !store.snapshot.accounts.isEmpty && !store.snapshot.configStatus.readOnly
        case #selector(clearAllFilters(_:)):
            return store.hasActiveFilters
        case #selector(openSelected(_:)), #selector(copySelectedLink(_:)):
            return store.selectedNotification != nil
        case #selector(markSelectedRead(_:)):
            return store.selectedNotification?.unread == true
        case #selector(markSelectedDone(_:)):
            guard let item = store.selectedNotification, item.unread else { return false }
            return store.account(for: item.accountId)?.capabilities.markAsDone == true
        case #selector(unsubscribeSelected(_:)):
            guard let item = store.selectedNotification else { return false }
            return store.account(for: item.accountId)?.capabilities.unsubscribeThread == true
        case #selector(markAllRead(_:)):
            return store.snapshot.unreadCount > 0
        default:
            return true
        }
    }

    // MARK: - Actions

    @objc private func openSettings(_ sender: Any?) { store.onOpenSettings?(nil) }
    @objc private func openMainWindow(_ sender: Any?) { store.onOpenMainWindow?() }
    @objc private func addAccount(_ sender: Any?) {
        store.onOpenSettings?(.accounts)
        store.presentingAddAccountForge = "github"
    }
    @objc private func focusSearch(_ sender: Any?) { store.focusSearchField() }
    @objc private func refreshNow(_ sender: Any?) { Task { await store.refreshNow(force: true) } }
    @objc private func groupByRepository(_ sender: Any?) { store.updateConfig { $0.ui.groupBy = "REPOSITORY" } }
    @objc private func groupByDate(_ sender: Any?) { store.updateConfig { $0.ui.groupBy = "DATE" } }
    @objc private func toggleParticipating(_ sender: Any?) { store.toggleParticipating() }
    @objc private func clearAllFilters(_ sender: Any?) { store.clearAllFilters() }
    @objc private func openSelected(_ sender: Any?) { store.openSelectedNotification() }
    @objc private func copySelectedLink(_ sender: Any?) { store.copySelectedNotificationLink() }
    @objc private func markSelectedRead(_ sender: Any?) { store.markSelectedAsRead() }
    @objc private func markSelectedDone(_ sender: Any?) { store.markSelectedAsDone() }
    @objc private func unsubscribeSelected(_ sender: Any?) { store.unsubscribeSelected() }
    @objc private func markAllRead(_ sender: Any?) { Task { await store.markAllRead() } }
    @objc private func openGitHubRepo(_ sender: Any?) { store.openExternalUrl("https://github.com/KaranocaVe/forgecue") }
    @objc private func openIssueTracker(_ sender: Any?) { store.openExternalUrl("https://github.com/KaranocaVe/forgecue/issues") }
}
