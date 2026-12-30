import AppKit
import ForgeCueFFI
import SwiftUI

/// Pure SwiftUI macOS Main Menu Bar commands (`the-menu-bar.md`, `keyboards.md`).
///
/// Strict HIG guarantees:
/// - Scoped via `@FocusedValue(\.inboxCommandContext)` so notification and search commands
///   automatically disable when Settings, modal sheets, or closed windows have focus.
/// - Conflict-free macOS shortcuts (`⌘0` Window > Inbox, `⌘1`–`⌘7` View > Go To, `⌥⌘C` Copy Link,
///   `⌥⌘P` Participating Only, `⌘F` / `⌥⌘F` Find) plus macOS 26/27 SF Symbol menu icon parity.
/// - Full parity with toolbar filter menus and row/repository context menus (`context-menus.md`).
public struct ForgeCueCommands: Commands {
    @Bindable var store: AppStore
    @FocusedValue(\.inboxCommandContext) private var inboxContext
    @FocusedValue(\.focusSearchAction) private var focusSearchAction
    let openInboxWindow: () -> Void
    let openSettingsWindow: (SettingsPane?) -> Void
    let openHelpWindow: () -> Void

    public init(
        store: AppStore,
        openInboxWindow: @escaping () -> Void,
        openSettingsWindow: @escaping (SettingsPane?) -> Void,
        openHelpWindow: @escaping () -> Void = {}
    ) {
        self.store = store
        self.openInboxWindow = openInboxWindow
        self.openSettingsWindow = openSettingsWindow
        self.openHelpWindow = openHelpWindow
    }

    public var body: some Commands {
        let lang = store.effectiveLanguage
        let readOnly = store.snapshot.configStatus.readOnly
        let hasAccounts = !store.snapshot.accounts.isEmpty

        // Application menu (ForgeCue > Check for Updates…)
        CommandGroup(after: .appInfo) {
            Button {
                store.updater.checkForUpdates()
            } label: {
                Label(L10n.t("menu.check_for_updates", language: lang), systemImage: "arrow.down.circle")
            }
            .disabled(!store.updater.canCheckForUpdates)
        }

        // File menu: New Account only (Open Inbox lives in Window menu per `the-menu-bar.md › Window menu`)
        CommandGroup(replacing: .newItem) {
            Button {
                store.presentAddAccountSheet(forge: "github", host: .settings)
            } label: {
                Label(L10n.t("accounts.add_button", language: lang), systemImage: "person.badge.plus")
            }
            .keyboardShortcut("n", modifiers: [.command, .shift])
            .disabled(store.addAccountSheetRequest != nil)
        }

        // Edit > Find (`⌘F`), strictly enabled only when an inbox search surface owns focus
        CommandGroup(after: .textEditing) {
            Divider()
            Button {
                (inboxContext?.focusSearch ?? focusSearchAction)?()
            } label: {
                Label(L10n.t("menu.find", language: lang), systemImage: "magnifyingglass")
            }
            .keyboardShortcut("f", modifiers: .command)
            .disabled(inboxContext == nil && focusSearchAction == nil)
        }

        // View menu additions: Refresh, Go To (`⌘1`–`⌘7`), Group By, Filters & Account Filter submenu
        CommandGroup(before: .toolbar) {
            Button {
                Task { await store.refreshNow(force: true) }
            } label: {
                Label(L10n.t("action.refresh", language: lang), systemImage: "arrow.clockwise")
            }
            .keyboardShortcut("r", modifiers: .command)
            .disabled(!hasAccounts || store.syncProgress.inProgress)

            Divider()

            Menu {
                smartDestinationButton(.inbox, key: "1", title: L10n.t("nav.inbox", language: lang), symbol: "tray.fill")
                smartDestinationButton(.unread, key: "2", title: L10n.t("sidebar.unread", language: lang), symbol: "envelope.badge.fill")
                smartDestinationButton(.reviewRequests, key: "3", title: L10n.t("sidebar.review_requests", language: lang), symbol: "eye.fill")
                smartDestinationButton(.mentions, key: "4", title: L10n.t("sidebar.mentions", language: lang), symbol: "at")
                smartDestinationButton(.alerts, key: "5", title: L10n.t("sidebar.alerts", language: lang), symbol: "exclamationmark.shield.fill")
                smartDestinationButton(.tasks, key: "6", title: L10n.t("sidebar.tasks", language: lang), symbol: "checklist")
                smartDestinationButton(.feeds, key: "7", title: L10n.t("sidebar.feeds", language: lang), symbol: "dot.radiowaves.up.forward")
            } label: {
                Label(L10n.t("menu.go_to", language: lang), systemImage: "sidebar.left")
            }

            Divider()

            Picker(
                L10n.t("menu.group_by", language: lang),
                selection: Binding(
                    get: { store.config.ui.groupBy },
                    set: { val in
                        store.updateConfig(
                            undoManager: activeUndoManager,
                            actionName: L10n.t("menu.group_by", language: lang)
                        ) { $0.ui.groupBy = val }
                    }
                )
            ) {
                Text(L10n.t("grouping.repository", language: lang)).tag("REPOSITORY")
                Text(L10n.t("grouping.date", language: lang)).tag("DATE")
                Text(L10n.t("grouping.account", language: lang)).tag("ACCOUNT")
                Text(L10n.t("grouping.source_category", language: lang)).tag("SOURCE_CATEGORY")
                Text(L10n.t("grouping.urgency", language: lang)).tag("URGENCY")
            }
            .disabled(readOnly)

            Toggle(
                L10n.t("menu.participating_only", language: lang),
                isOn: Binding(
                    get: { store.config.settings.participating },
                    set: { _ in store.toggleParticipating(undoManager: activeUndoManager) }
                )
            )
            .keyboardShortcut("p", modifiers: [.command, .option])
            .disabled(!hasAccounts || readOnly)

            Toggle(
                L10n.t("filters.hide_bots", language: lang),
                isOn: Binding(
                    get: { store.config.filters.hideBots },
                    set: { val in
                        store.updateConfig(
                            undoManager: activeUndoManager,
                            actionName: L10n.t("filters.hide_bots", language: lang)
                        ) { $0.filters.hideBots = val }
                    }
                )
            )
            .disabled(readOnly)

            // Keep menu groups visually uniform (`menus.md › Icons`): separate iconless Pickers/Toggles from iconful Filter actions.
            Divider()

            if store.snapshot.accounts.count > 1 {
                Menu {
                    ForEach(store.snapshot.accounts, id: \.id) { acct in
                        Toggle(
                            "\(PresentationMapping.displayAccountHandle(acct)) (\(PresentationMapping.displayHost(acct.hostname, forge: acct.forge)))",
                            isOn: Binding(
                                get: { store.localAccountFilters.contains(acct.id) },
                                set: { _ in store.toggleLocalAccountFilter(acct.id, undoManager: activeUndoManager) }
                            )
                        )
                    }
                } label: {
                    Label(L10n.t("filters.accounts", language: lang), systemImage: "person.2")
                }
            }

            Button {
                openSettingsWindow(.filters)
            } label: {
                Label(L10n.t("menu.manage_filters", language: lang), systemImage: "line.3.horizontal.decrease")
            }

            Button {
                store.requestClearAllFilters(host: activeConfirmationHost, undoManager: activeUndoManager)
            } label: {
                Label(L10n.t("filters.clear_all_ellipsis", language: lang), systemImage: "xmark.circle")
            }
            .keyboardShortcut("x", modifiers: [.command, .option])
            .disabled(!store.hasActiveFilters)

            Divider()
        }

        // Dedicated app-specific Notification menu (`the-menu-bar.md`), strictly scoped to focused Inbox/Popover
        CommandMenu(L10n.t("menu.notification", language: lang)) {
            let ctx = inboxContext

            Button {
                ctx?.openSelected()
            } label: {
                Label(L10n.t("action.open_in_browser", language: lang), systemImage: "arrow.up.right.square")
            }
            .keyboardShortcut(.return, modifiers: .command)
            .disabled(ctx?.canOpen != true)

            Button {
                ctx?.copySelected()
            } label: {
                Label(L10n.t("action.copy_link", language: lang), systemImage: "link")
            }
            .keyboardShortcut("c", modifiers: [.command, .option])
            .disabled(ctx?.canCopy != true)

            Divider()

            Button {
                ctx?.markSelectedRead()
            } label: {
                Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open")
            }
            .keyboardShortcut("r", modifiers: [.command, .shift])
            .disabled(ctx?.canMarkRead != true)

            Button {
                ctx?.markSelectedDone()
            } label: {
                Label(
                    ctx?.doneLabel ?? L10n.t("action.mark_done", language: lang),
                    systemImage: ctx?.doneSymbol ?? "checkmark"
                )
            }
            .keyboardShortcut("d", modifiers: .command)
            .disabled(ctx?.canMarkDone != true)

            Button {
                ctx?.unsubscribeSelected()
            } label: {
                Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
            }
            .keyboardShortcut("u", modifiers: [.command, .shift])
            .disabled(ctx?.canUnsubscribe != true)

            Button {
                ctx?.resolveSelected()
            } label: {
                Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
            }
            .keyboardShortcut("r", modifiers: [.command, .shift, .option])
            .disabled(ctx?.canResolve != true)

            Divider()

            let repoReadTitle: String = if let repo = ctx?.selectedRepoLabel, !repo.isEmpty {
                L10n.f("action.mark_repo_read_named", language: lang, repo)
            } else {
                L10n.t("action.mark_group_read", language: lang)
            }
            Button {
                ctx?.markRepoRead()
            } label: {
                Label(repoReadTitle, systemImage: "envelope.open")
            }
            .disabled(ctx?.canMarkRepoRead != true)

            let repoDoneUsesDismiss = ctx?.repoDoneUsesDismiss == true
            let repoDoneTitle: String = if let repo = ctx?.selectedRepoLabel, !repo.isEmpty {
                L10n.f(
                    repoDoneUsesDismiss ? "action.mark_repo_dismiss_named" : "action.mark_repo_done_named",
                    language: lang,
                    repo
                )
            } else {
                L10n.t(
                    repoDoneUsesDismiss ? "action.mark_group_dismiss" : "action.mark_group_done",
                    language: lang
                )
            }
            Button {
                ctx?.markRepoDone()
            } label: {
                Label(repoDoneTitle, systemImage: repoDoneUsesDismiss ? "checkmark.circle" : "checkmark")
            }
            .disabled(ctx?.canMarkRepoDone != true)

            Divider()

            Button {
                ctx?.requestMarkAllRead()
            } label: {
                Label(L10n.t("action.mark_all_read_ellipsis", language: lang), systemImage: "envelope.open.fill")
            }
            .keyboardShortcut("m", modifiers: [.command, .shift])
            .disabled(ctx == nil || store.snapshot.unreadCount == 0 || store.isMarkingAllRead)

            Button {
                store.openAccountWebShortcut("notifications")
            } label: {
                Label(L10n.t("menu.open_web_notifications", language: lang), systemImage: "globe")
            }
            .disabled(!hasAccounts)
        }

        // Window menu (`the-menu-bar.md › Window menu`)
        CommandGroup(before: .windowList) {
            Button {
                openInboxWindow()
            } label: {
                Label(L10n.t("action.open_window", language: lang), systemImage: "macwindow")
            }
            .keyboardShortcut("0", modifiers: .command)
            Divider()
        }

        // Help menu: in-app Keyboard Shortcuts & Search Reference + GitHub links (`offering-help.md`)
        CommandGroup(replacing: .help) {
            Button {
                openHelpWindow()
            } label: {
                Label(L10n.t("menu.forgecue_help", language: lang), systemImage: "questionmark.circle")
            }
            .keyboardShortcut("?", modifiers: .command)

            Divider()

            Button {
                store.openExternalUrl("https://github.com/KaranocaVe/forgecue", forceForeground: true)
            } label: {
                Label(L10n.t("menu.github_repo", language: lang), systemImage: "globe")
            }

            Button {
                store.openExternalUrl("https://github.com/KaranocaVe/forgecue/issues", forceForeground: true)
            } label: {
                Label(L10n.t("menu.report_issue", language: lang), systemImage: "exclamationmark.bubble")
            }
        }
    }

    private var activeUndoManager: UndoManager? {
        NSApp.keyWindow?.undoManager
    }

    private var activeConfirmationHost: PresentationHost {
        if let ctxHost = inboxContext?.host {
            return ctxHost
        }
        if let keyWin = NSApp.keyWindow {
            let id = (keyWin.identifier?.rawValue ?? "").lowercased()
            let cls = NSStringFromClass(type(of: keyWin))
            if id.contains("settings") || id.contains("preferences") || cls.contains("Settings") {
                return .settings
            }
        }
        return .mainWindow
    }

    private func smartDestinationButton(
        _ destination: SidebarDestination,
        key: KeyEquivalent,
        title: String,
        symbol: String
    ) -> some View {
        Toggle(
            isOn: Binding(
                get: { store.sidebarSelection == destination },
                set: { _ in
                    store.sidebarSelection = destination
                    openInboxWindow()
                }
            )
        ) {
            Label(title, systemImage: symbol)
        }
        .keyboardShortcut(key, modifiers: .command)
    }
}
