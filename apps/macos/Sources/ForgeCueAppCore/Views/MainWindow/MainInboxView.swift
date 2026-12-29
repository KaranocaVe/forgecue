import AppKit
import ForgeCueFFI
import SwiftUI

/// Native macOS 26/27 3-column Main Inbox Window modeled directly on Apple Reminders,
/// Apple Passwords, and Apple Mail.
///
/// Dynamic HIG invariants:
/// - Stable `List` identity (zero `NSTableView` teardown on background sync, triage, or search typing).
/// - Full multi-selection (`Set<String>`), double-click-to-open, `.contextMenu(forSelectionType:)`,
///   `⌫` delete, `⌘C` copy, `.draggable`, `ShareLink`, and `UndoManager` (`⌘Z`) forgiveness.
/// - Focused `@FocusedSceneValue(\.inboxCommandContext)` preventing background command leakage.
/// - Dynamic search scopes, suggestions, real `NSSearchToolbarItem` `⌘F`/`⌥⌘F` re-focus, and Split View support (`minWidth: 700`).
public struct MainInboxView: View {
    private static let splitVisibilityDefaultsKey = "forgecue.window.splitVisibility"

    @Bindable var store: AppStore
    @State var columnVisibility: NavigationSplitViewVisibility = {
        switch UserDefaults.standard.string(forKey: MainInboxView.splitVisibilityDefaultsKey) {
        case "doubleColumn": return .doubleColumn
        case "detailOnly": return .detailOnly
        default: return .all
        }
    }()
    @State var isSearchPresented: Bool = false
    @State var hoveredRepoSectionId: String?
    @State var touchRevealedRepoSectionId: String?
    @State var autoCollapsedSidebar: Bool = false
    @Environment(\.colorScheme) var colorScheme
    @Environment(\.colorSchemeContrast) var contrast
    @Environment(\.accessibilityReduceTransparency) var reduceTransparency
    @Environment(\.controlActiveState) var controlActiveState
    @Environment(\.undoManager) var undoManager

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let selectedItems = store.selectedNotifications
        let hasActiveModal = (store.addAccountSheetRequest?.host == .mainWindow) || store.presentingHelpSheet

        searchableSplitView(lang: lang, selectedItems: selectedItems)
            .focusedSceneValue(\.focusSearchAction, hasActiveModal ? nil : activateMainToolbarSearch)
            .focusedSceneValue(\.inboxCommandContext, hasActiveModal ? nil : buildCommandContext(lang: lang))
            .sheet(
                item: Binding<AddAccountSheetRequest?>(
                    get: { store.addAccountSheetRequest?.host == .mainWindow ? store.addAccountSheetRequest : nil },
                    set: { if $0 == nil { store.dismissAddAccountSheet() } }
                )
            ) { req in
                AddAccountSheet(
                    store: store,
                    initialForge: req.forge,
                    initialHostname: req.hostname
                )
            }
            .sheet(isPresented: $store.presentingHelpSheet) {
                HelpShortcutsSheet(language: lang)
            }
            .modifier(HostScopedConfirmationModifier(store: store, host: .mainWindow))
            .onChange(of: columnVisibility) { _, newValue in
                guard !autoCollapsedSidebar else { return }
                let encoded: String = switch newValue {
                case .doubleColumn: "doubleColumn"
                case .detailOnly: "detailOnly"
                default: "all"
                }
                UserDefaults.standard.set(encoded, forKey: Self.splitVisibilityDefaultsKey)
            }
            .onGeometryChange(for: CGFloat.self) { proxy in
                proxy.size.width
            } action: { newWidth in
                // Keep 3-column layout clipped-free on narrow windows / Split View (`sidebars.md`).
                // Sum of 3-column minimums = 196 + 272 + 332 = 800pt; auto-collapse sidebar below 840pt.
                if newWidth < 840 && columnVisibility == .all {
                    autoCollapsedSidebar = true
                    columnVisibility = .doubleColumn
                } else if newWidth >= 880 && autoCollapsedSidebar && columnVisibility == .doubleColumn {
                    autoCollapsedSidebar = false
                    columnVisibility = .all
                }
            }
            .onChange(of: controlActiveState) { _, state in
                if state != .key {
                    hoveredRepoSectionId = nil
                    touchRevealedRepoSectionId = nil
                }
            }
            .onAppear {
                store.handleSurfaceFocused()
                if store.selectedNotificationKeys.isEmpty, let first = store.visibleNotifications.first {
                    store.selectedNotificationKeys = [first.compositeKey]
                }
            }
            .frame(minWidth: 700, minHeight: 520)
    }

    @ViewBuilder
    private func searchableSplitView(lang: AppLanguage, selectedItems: [FfiNotification]) -> some View {
        splitViewContent(lang: lang, selectedItems: selectedItems)
            .navigationTitle(currentWindowTitle(lang: lang))
            .navigationSubtitle(store.currentWindowSubtitle(language: lang))
            .searchable(
                text: $store.mainSearchText,
                isPresented: $isSearchPresented,
                placement: .toolbar,
                prompt: searchPrompt(lang: lang)
            )
            .searchScopes($store.mainSearchScope) {
                if store.sidebarSelection != .inbox {
                    Text(currentWindowTitle(lang: lang)).tag(InboxSearchScope.currentView)
                    Text(L10n.t("search.scope.all_notifications", language: lang)).tag(InboxSearchScope.allNotifications)
                }
            }
            .searchSuggestions {
                if store.mainSearchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text("urgency:high").searchCompletion("urgency:high ")
                    Text("reason:review_requested").searchCompletion("reason:review_requested ")
                    Text("reason:mention").searchCompletion("reason:mention ")
                    Text("source:github").searchCompletion("source:github ")
                }
            }
            .onSubmit(of: .search) {
                if let first = store.visibleNotifications.first {
                    store.selectedNotificationKeys = [first.compositeKey]
                }
                NSApp.keyWindow?.makeFirstResponder(nil)
            }
    }

    @ViewBuilder
    private func splitViewContent(lang: AppLanguage, selectedItems: [FfiNotification]) -> some View {
        NavigationSplitView(columnVisibility: $columnVisibility) {
            sidebar(lang: lang)
                .navigationSplitViewColumnWidth(min: 196, ideal: 232, max: 280)
        } content: {
            contentColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 272, ideal: 360, max: 480)
                .toolbar {
                    contentToolbar(lang: lang)
                }
        } detail: {
            detailColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 332, ideal: 480)
                .toolbar {
                    detailToolbar(lang: lang, selectedItems: selectedItems)
                }
        }
    }

    @ToolbarContentBuilder
    private func contentToolbar(lang: AppLanguage) -> some ToolbarContent {
        ToolbarItemGroup(placement: .primaryAction) {
            if store.syncProgress.inProgress {
                ForgeCueSyncProgressIndicator(progress: store.syncProgress, language: lang)
            }

            Button {
                Task { await store.refreshNow(force: true) }
            } label: {
                Label(L10n.t("action.refresh", language: lang), systemImage: "arrow.clockwise")
            }
            .disabled(store.syncProgress.inProgress || store.snapshot.accounts.isEmpty)
            .help(L10n.t("tooltip.refresh", language: lang))

            Menu {
                InboxFilterMenuContent(store: store, language: lang, host: .mainWindow)
            } label: {
                let filterActive = store.activeFilterCount > 0 || store.config.settings.participating
                Label(
                    L10n.t("nav.filters", language: lang),
                    systemImage: filterActive
                        ? "line.3.horizontal.decrease.circle.fill"
                        : "line.3.horizontal.decrease"
                )
            }
            .menuIndicator(.hidden)
            .help(L10n.t("tooltip.filters", language: lang))
            .accessibilityValue(
                store.activeFilterCount > 0
                    ? L10n.plural("filters.active_summary", count: store.activeFilterCount, language: lang)
                    : ""
            )
        }
    }

    @ToolbarContentBuilder
    private func detailToolbar(lang: AppLanguage, selectedItems: [FfiNotification]) -> some ToolbarContent {
        ToolbarItemGroup(placement: .primaryAction) {
            let single = store.selectedNotification
            let singleAccount = single.flatMap { store.account(for: $0.accountId) }
            let canDone = selectedItems.contains {
                PresentationMapping.canMarkAsDone($0, account: store.account(for: $0.accountId))
            }
            let canRead = selectedItems.contains(where: \.unread)
            let canUnsub = selectedItems.contains {
                store.account(for: $0.accountId)?.capabilities.unsubscribeThread == true
            }
            let doneLabel = L10n.doneActionLabel(
                capabilities: singleAccount?.capabilities,
                language: lang
            )
            let doneSymbol = L10n.doneActionSymbol(capabilities: singleAccount?.capabilities)

            Button {
                store.markSelectedAsDone(undoManager: undoManager)
            } label: {
                Label(doneLabel, systemImage: doneSymbol)
            }
            .disabled(!canDone)
            .help(L10n.t("tooltip.mark_done", language: lang))

            Button {
                store.markSelectedAsRead()
            } label: {
                Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open")
            }
            .disabled(!canRead)
            .help(L10n.t("tooltip.mark_read", language: lang))

            Button {
                store.unsubscribeSelected(undoManager: undoManager)
            } label: {
                Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
            }
            .disabled(!canUnsub)
            .help(L10n.t("tooltip.unsubscribe", language: lang))
        }

        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            ToolbarSpacer(.fixed)
        }
        #endif

        ToolbarItemGroup(placement: .primaryAction) {
            Button {
                store.openSelectedNotification()
            } label: {
                Label(L10n.t("action.open_in_browser", language: lang), systemImage: "arrow.up.right.square")
            }
            .disabled(selectedItems.isEmpty)
            .help(L10n.t("tooltip.open_in_browser", language: lang))

            if let single = store.selectedNotification,
               let shareUrl = NotificationTransferItem(notification: single).url
            {
                ShareLink(item: shareUrl, subject: Text(single.title)) {
                    Label(L10n.t("action.share", language: lang), systemImage: "square.and.arrow.up")
                }
                .help(L10n.t("tooltip.share_notification", language: lang))
            } else {
                Button {} label: {
                    Label(L10n.t("action.share", language: lang), systemImage: "square.and.arrow.up")
                }
                .disabled(true)
                .help(L10n.t("tooltip.share_notification", language: lang))
            }

            Menu {
                let canResolve = selectedItems.contains {
                    store.account(for: $0.accountId)?.capabilities.remoteResolve == true
                }
                if canResolve {
                    Button {
                        store.resolveSelectedNotification(undoManager: undoManager)
                    } label: {
                        Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
                    }
                    Divider()
                }

                Button {
                    store.copySelectedNotificationLink()
                } label: {
                    Label(
                        L10n.t(selectedItems.count > 1 ? "action.copy_links" : "action.copy_link", language: lang),
                        systemImage: "link"
                    )
                }
                .disabled(selectedItems.isEmpty)

                Button {
                    store.requestMarkAllRead(host: .mainWindow)
                } label: {
                    Label(L10n.t("action.mark_all_read_ellipsis", language: lang), systemImage: "envelope.open")
                }
                .disabled(store.snapshot.unreadCount == 0 || store.isMarkingAllRead)

                if !store.snapshot.accounts.isEmpty {
                    Button {
                        store.openAccountWebShortcut("notifications")
                    } label: {
                        Label(L10n.t("menu.open_web_notifications", language: lang), systemImage: "globe")
                    }
                }

                Divider()

                Button {
                    store.presentAddAccountSheet(forge: "github", host: .settings)
                } label: {
                    Label(L10n.t("accounts.add_button", language: lang), systemImage: "person.badge.plus")
                }

                Button {
                    store.openSettings(pane: nil)
                } label: {
                    Label(L10n.t("menu.settings", language: lang), systemImage: "gearshape")
                }
            } label: {
                Label(L10n.t("menu.more", language: lang), systemImage: "ellipsis")
            }
            .menuIndicator(.hidden)
            .help(L10n.t("tooltip.more_actions", language: lang))
        }
    }

    // MARK: - Scoped Command Context & Real Search Re-Focus

    private func activateMainToolbarSearch() {
        isSearchPresented = true
        // When `.searchable` is already presented, toggling `isSearchPresented = true` is a SwiftUI no-op;
        // explicitly ask AppKit's `NSSearchToolbarItem` to focus the search field (`keyboards.md`).
        DispatchQueue.main.async {
            if let toolbar = NSApp.keyWindow?.toolbar,
               let searchItem = toolbar.items.compactMap({ $0 as? NSSearchToolbarItem }).first
            {
                searchItem.beginSearchInteraction()
            }
        }
    }

    private func isEditingTextField() -> Bool {
        guard let responder = NSApp.keyWindow?.firstResponder else { return false }
        return responder is NSTextView || responder is NSTextField
    }

    private func buildCommandContext(lang: AppLanguage) -> InboxCommandContext {
        let items = store.selectedNotifications
        let first = items.first
        let firstAccount = first.flatMap { store.account(for: $0.accountId) }
        let canDone = items.contains { PresentationMapping.canMarkAsDone($0, account: store.account(for: $0.accountId)) }
        let canRead = items.contains(where: \.unread)
        let canUnsub = items.contains { store.account(for: $0.accountId)?.capabilities.unsubscribeThread == true }
        let canResolve = items.contains { store.account(for: $0.accountId)?.capabilities.remoteResolve == true }
        let doneLabel = L10n.doneActionLabel(capabilities: firstAccount?.capabilities, language: lang)
        let doneSymbol = L10n.doneActionSymbol(capabilities: firstAccount?.capabilities)

        let repoUnread = first.map { item in
            store.visibleNotifications.contains {
                $0.accountId == item.accountId && $0.repoFullName == item.repoFullName && $0.unread
            }
        } ?? false
        let repoAllowSafeDone = repoUnread && PresentationMapping.isSafeForAutoDone(firstAccount)

        return InboxCommandContext(
            host: .mainWindow,
            selectedCount: items.count,
            canOpen: !items.isEmpty,
            canCopy: !items.isEmpty,
            canMarkRead: canRead,
            canMarkDone: canDone,
            doneLabel: doneLabel,
            doneSymbol: doneSymbol,
            canUnsubscribe: canUnsub,
            canResolve: canResolve,
            canMarkRepoRead: repoUnread,
            canMarkRepoDone: repoAllowSafeDone,
            selectedRepoLabel: first.map { PresentationMapping.displayContainerName(for: $0) },
            canSelectAll: !store.visibleNotifications.isEmpty,
            openSelected: {
                guard !isEditingTextField() else { return }
                store.openSelectedNotification()
            },
            copySelected: {
                store.copySelectedNotificationLink()
            },
            markSelectedRead: {
                guard !isEditingTextField() else { return }
                store.markSelectedAsRead()
            },
            markSelectedDone: {
                guard !isEditingTextField() else { return }
                store.markSelectedAsDone(undoManager: undoManager)
            },
            unsubscribeSelected: {
                guard !isEditingTextField() else { return }
                store.unsubscribeSelected(undoManager: undoManager)
            },
            resolveSelected: {
                guard !isEditingTextField() else { return }
                store.resolveSelectedNotification(undoManager: undoManager)
            },
            markRepoRead: {
                guard let first else { return }
                store.requestMarkRepository(
                    accountId: first.accountId,
                    repoFullName: first.repoFullName,
                    asDone: false,
                    undoManager: undoManager
                )
            },
            markRepoDone: {
                guard let first else { return }
                store.requestMarkRepository(
                    accountId: first.accountId,
                    repoFullName: first.repoFullName,
                    asDone: true,
                    undoManager: undoManager
                )
            },
            selectAll: {
                store.selectedNotificationKeys = Set(store.visibleNotifications.map(\.compositeKey))
            },
            requestMarkAllRead: {
                store.requestMarkAllRead(host: .mainWindow)
            },
            focusSearch: {
                activateMainToolbarSearch()
            }
        )
    }

    // MARK: - Dynamic Window Title, Scoped Search Prompt & Column 3 Detail

    func currentWindowTitle(lang: AppLanguage) -> String {
        switch store.sidebarSelection {
        case .inbox: return L10n.t("nav.inbox", language: lang)
        case .unread: return L10n.t("sidebar.unread", language: lang)
        case .reviewRequests: return L10n.t("sidebar.review_requests", language: lang)
        case .mentions: return L10n.t("sidebar.mentions", language: lang)
        case .alerts: return L10n.t("sidebar.alerts", language: lang)
        case .tasks: return L10n.t("sidebar.tasks", language: lang)
        case .feeds: return L10n.t("sidebar.feeds", language: lang)
        case .account(let aid):
            return store.account(for: aid).map(PresentationMapping.displayAccountHandle)
                ?? L10n.t("settings.pane.accounts", language: lang)
        case .container(_, let fullName):
            return PresentationMapping.displayContainerName(fullName)
        }
    }

    private func searchPrompt(lang: AppLanguage) -> String {
        if store.sidebarSelection == .inbox || store.mainSearchScope == .allNotifications {
            return L10n.t("search.placeholder", language: lang)
        }
        return L10n.f("search.placeholder_scoped", language: lang, currentWindowTitle(lang: lang))
    }

    @ViewBuilder
    private func detailColumn(lang: AppLanguage) -> some View {
        let items = store.selectedNotifications
        if items.count > 1 {
            MultiSelectionDetailView(store: store, items: items)
        } else if let selected = items.first {
            NotificationDetailView(store: store, notification: selected)
        } else {
            ContentUnavailableView {
                Label(L10n.t("detail.no_selection.title", language: lang), systemImage: "bell")
            } description: {
                Text(L10n.t("detail.no_selection.subtitle", language: lang))
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(nsColor: .textBackgroundColor))
        }
    }
}
