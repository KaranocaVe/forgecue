import ForgeCueFFI
import SwiftUI

/// Pure SwiftUI macOS Main Menu Bar commands (`the-menu-bar.md`, `keyboards.md`).
///
/// Guarantees every toolbar and contextual action is reachable from the menu bar
/// with conflict-free standard macOS keyboard shortcuts (`⇧⌘R` for Mark Read instead of
/// system-reserved `⌘E` Use Selection for Find) and focused-window `⌘F` routing.
public struct ForgeCueCommands: Commands {
    @Bindable var store: AppStore
    @FocusedValue(\.focusSearchAction) private var focusSearchAction
    let openInboxWindow: () -> Void
    let openSettingsWindow: (SettingsPane?) -> Void

    public init(
        store: AppStore,
        openInboxWindow: @escaping () -> Void,
        openSettingsWindow: @escaping (SettingsPane?) -> Void
    ) {
        self.store = store
        self.openInboxWindow = openInboxWindow
        self.openSettingsWindow = openSettingsWindow
    }

    public var body: some Commands {
        let lang = store.effectiveLanguage

        // Application menu (ForgeCue > Check for Updates…)
        CommandGroup(after: .appInfo) {
            Button(L10n.t("menu.check_for_updates", language: lang)) {
                store.updater.checkForUpdates()
            }
            .disabled(!store.updater.canCheckForUpdates)
        }

        // File menu additions
        CommandGroup(replacing: .newItem) {
            Button(L10n.t("action.open_window", language: lang)) {
                openInboxWindow()
            }
            .keyboardShortcut("1", modifiers: .command)

            Button(L10n.t("accounts.add_button", language: lang)) {
                store.presentAddAccountSheet(forge: "github", host: .settings)
            }
            .keyboardShortcut("n", modifiers: [.command, .shift])
        }

        // Edit > Find
        CommandGroup(after: .textEditing) {
            Divider()
            Button(L10n.t("menu.find", language: lang)) {
                if let focused = focusSearchAction {
                    focused()
                } else {
                    store.focusSearchField()
                }
            }
            .keyboardShortcut("f", modifiers: .command)
        }

        // View menu additions
        CommandGroup(before: .toolbar) {
            Button(L10n.t("action.refresh", language: lang)) {
                Task { await store.refreshNow(force: true) }
            }
            .keyboardShortcut("r", modifiers: .command)
            .disabled(store.snapshot.accounts.isEmpty || store.syncProgress.inProgress)

            Divider()

            Picker(
                L10n.t("menu.group_by", language: lang),
                selection: Binding(
                    get: { store.config.ui.groupBy },
                    set: { val in store.updateConfig { $0.ui.groupBy = val } }
                )
            ) {
                Text(L10n.t("grouping.repository", language: lang)).tag("REPOSITORY")
                Text(L10n.t("grouping.date", language: lang)).tag("DATE")
                Text(L10n.t("grouping.account", language: lang)).tag("ACCOUNT")
                Text(L10n.t("grouping.source_category", language: lang)).tag("SOURCE_CATEGORY")
                Text(L10n.t("grouping.urgency", language: lang)).tag("URGENCY")
            }
            .disabled(store.snapshot.configStatus.readOnly)

            Toggle(
                L10n.t("menu.participating_only", language: lang),
                isOn: Binding(
                    get: { store.config.settings.participating },
                    set: { _ in store.toggleParticipating() }
                )
            )
            .keyboardShortcut("p", modifiers: [.command, .shift])
            .disabled(store.snapshot.accounts.isEmpty || store.snapshot.configStatus.readOnly)

            Button(L10n.t("menu.manage_filters", language: lang)) {
                openSettingsWindow(.filters)
            }

            Button(L10n.t("filters.clear_all", language: lang)) {
                store.clearAllFilters()
            }
            .keyboardShortcut("x", modifiers: [.command, .option])
            .disabled(!store.hasActiveFilters)

            Divider()
        }

        // Dedicated app-specific Notification menu (`the-menu-bar.md`)
        CommandMenu(L10n.t("menu.notification", language: lang)) {
            let selected = store.activeActionNotification
            let selectedAccount = selected.flatMap { store.account(for: $0.accountId) }

            Button(L10n.t("action.open_in_browser", language: lang)) {
                store.openActiveNotification()
            }
            .keyboardShortcut(.return, modifiers: .command)
            .disabled(selected == nil)

            Button(L10n.t("action.copy_link", language: lang)) {
                store.copyActiveNotificationLink()
            }
            .keyboardShortcut("c", modifiers: [.command, .shift])
            .disabled(selected == nil)

            Divider()

            Button(L10n.t("action.mark_read", language: lang)) {
                store.markActiveAsRead()
            }
            .keyboardShortcut("r", modifiers: [.command, .shift])
            .disabled(selected?.unread != true)

            let canDone = selected.map { PresentationMapping.canMarkAsDone($0, account: selectedAccount) } ?? false

            Button(L10n.doneActionLabel(doneSemantics: selectedAccount?.capabilities.doneSemantics, language: lang)) {
                store.markActiveAsDone()
            }
            .keyboardShortcut("d", modifiers: .command)
            .disabled(!canDone)

            Button(L10n.t("action.unsubscribe", language: lang)) {
                store.unsubscribeActive()
            }
            .keyboardShortcut("u", modifiers: [.command, .shift])
            .disabled(selected == nil || selectedAccount?.capabilities.unsubscribeThread != true)

            Button(L10n.t("action.resolve_remote", language: lang)) {
                store.resolveActiveNotification()
            }
            .keyboardShortcut("r", modifiers: [.command, .shift, .option])
            .disabled(selected == nil || selectedAccount?.capabilities.remoteResolve != true)

            Divider()

            Button(L10n.t("action.mark_all_read", language: lang)) {
                Task { await store.markAllRead() }
            }
            .keyboardShortcut("m", modifiers: [.command, .shift])
            .disabled(store.snapshot.unreadCount == 0)

            Button(L10n.t("menu.open_web_notifications", language: lang)) {
                store.openAccountWebShortcut("notifications")
            }
            .disabled(store.snapshot.accounts.isEmpty)
        }

        // Help menu links
        CommandGroup(replacing: .help) {
            Button(L10n.t("menu.github_repo", language: lang)) {
                store.openExternalUrl("https://github.com/KaranocaVe/forgecue")
            }
            Button(L10n.t("menu.report_issue", language: lang)) {
                store.openExternalUrl("https://github.com/KaranocaVe/forgecue/issues")
            }
        }
    }
}
