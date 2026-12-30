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
    @State var autoCollapsedSidebar: Bool = false
    @State var isAutoUpdatingVisibility: Bool = false
    @State var lastObservedWidth: CGFloat?
    @FocusState var isInboxListFocused: Bool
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
                HelpShortcutsSheet(
                    language: lang,
                    globalShortcut: store.config.platform.openShortcut
                )
            }
            .modifier(HostScopedConfirmationModifier(store: store, host: .mainWindow))
            .onChange(of: columnVisibility) { _, newValue in
                if isAutoUpdatingVisibility {
                    isAutoUpdatingVisibility = false
                    return
                }
                autoCollapsedSidebar = false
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
                guard newWidth > 0 else { return }
                let previousWidth = lastObservedWidth
                lastObservedWidth = newWidth
                // Keep 3-column layout clip-free on narrow windows / Split View (`sidebars.md`).
                // Sum of 3-column minimums = 210 + 264 + 326 = 800pt; auto-collapse when opening below
                // 820pt or crossing below 820pt from >= 820pt, and restore at >= 840pt so 850pt stays 3-column.
                let enteredNarrowMode = (previousWidth == nil || previousWidth! >= 820) && newWidth < 820
                if enteredNarrowMode, columnVisibility == .all {
                    autoCollapsedSidebar = true
                    isAutoUpdatingVisibility = true
                    columnVisibility = .doubleColumn
                } else if newWidth >= 840 && autoCollapsedSidebar && columnVisibility == .doubleColumn {
                    autoCollapsedSidebar = false
                    isAutoUpdatingVisibility = true
                    columnVisibility = .all
                }
            }
            .onChange(of: controlActiveState) { _, state in
                if state != .key {
                    hoveredRepoSectionId = nil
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
                focusInboxList()
            }
    }

    @ViewBuilder
    private func splitViewContent(lang: AppLanguage, selectedItems: [FfiNotification]) -> some View {
        NavigationSplitView(columnVisibility: $columnVisibility) {
            sidebar(lang: lang)
                .navigationSplitViewColumnWidth(min: 210, ideal: 232, max: 280)
        } content: {
            contentColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 264, ideal: 360, max: 480)
                .toolbar {
                    contentToolbar(lang: lang)
                }
        } detail: {
            detailColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 326, ideal: 480)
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
                let filterActive = store.activeFilterCount > 0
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
            let batchDone = L10n.batchDonePresentation(
                items: selectedItems,
                accountFor: store.account(for:),
                language: lang
            )
            let canDone = batchDone.eligibleCount > 0
            let canRead = selectedItems.contains(where: \.unread)
            let canUnsub = selectedItems.contains {
                store.account(for: $0.accountId)?.capabilities.unsubscribeThread == true
            }

            Button(role: (batchDone.isDestructive && !batchDone.isMixedDestructive) ? .destructive : nil) {
                store.markSelectedAsDone(undoManager: undoManager)
            } label: {
                Label(batchDone.label, systemImage: batchDone.symbolName)
            }
            .disabled(!canDone)
            .help(batchDone.tooltip)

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

    func focusInboxList() {
        isInboxListFocused = true
        DispatchQueue.main.async {
            guard let window = NSApp.keyWindow,
                  let contentView = window.contentView
            else { return }
            if let current = window.firstResponder, !(current is NSTextView || current is NSTextField) {
                return
            }
            let tables = Self.findFocusableTableViews(in: contentView)
                .sorted { $0.convert($0.bounds, to: nil).minX < $1.convert($1.bounds, to: nil).minX }
            // In 3-column mode, the leftmost NSTableView is the sidebar outline view and the next is the inbox list.
            let target = tables.count > 1 ? tables[1] : tables.first
            if let target {
                window.makeFirstResponder(target)
            }
        }
    }

    private static func findFocusableTableViews(in root: NSView) -> [NSTableView] {
        var result: [NSTableView] = []
        if let table = root as? NSTableView, !table.isHiddenOrHasHiddenAncestor, table.acceptsFirstResponder {
            result.append(table)
        }
        for subview in root.subviews {
            result.append(contentsOf: findFocusableTableViews(in: subview))
        }
        return result
    }

    private func buildCommandContext(lang: AppLanguage) -> InboxCommandContext {
        let items = store.selectedNotifications
        let batchDone = L10n.batchDonePresentation(
            items: items,
            accountFor: store.account(for:),
            language: lang
        )
        let canDone = batchDone.eligibleCount > 0
        let canRead = items.contains(where: \.unread)
        let canUnsub = items.contains { store.account(for: $0.accountId)?.capabilities.unsubscribeThread == true }
        let canResolve = items.contains { store.account(for: $0.accountId)?.capabilities.remoteResolve == true }

        let distinctRepos = Set(items.map { "\($0.accountId):\($0.repoFullName)" })
        let isSingleRepoGrouped = (store.config.ui.groupBy == "REPOSITORY") && distinctRepos.count == 1
        let singleRepoItem = isSingleRepoGrouped ? items.first : nil
        let singleRepoAccount = singleRepoItem.flatMap { store.account(for: $0.accountId) }
        let repoUnread = singleRepoItem.map { item in
            store.visibleNotifications.contains {
                $0.accountId == item.accountId && $0.repoFullName == item.repoFullName && $0.unread
            }
        } ?? false
        let repoAllowSafeDone = repoUnread && PresentationMapping.isSafeForAutoDone(singleRepoAccount)
        let repoDoneUsesDismiss = singleRepoAccount?.capabilities.doneSemantics == "local_dismiss"

        return InboxCommandContext(
            host: .mainWindow,
            selectedCount: items.count,
            canOpen: !items.isEmpty,
            canCopy: !items.isEmpty,
            canMarkRead: canRead,
            canMarkDone: canDone,
            doneLabel: batchDone.label,
            doneSymbol: batchDone.symbolName,
            canUnsubscribe: canUnsub,
            canResolve: canResolve,
            canMarkRepoRead: repoUnread,
            canMarkRepoDone: repoAllowSafeDone,
            repoDoneUsesDismiss: repoDoneUsesDismiss,
            selectedRepoLabel: singleRepoItem.map { PresentationMapping.displayContainerName(for: $0) },
            canSelectAll: !store.visibleNotifications.isEmpty,
            openSelected: {
                store.openSelectedNotification()
            },
            copySelected: {
                store.copySelectedNotificationLink()
            },
            markSelectedRead: {
                store.markSelectedAsRead()
            },
            markSelectedDone: {
                store.markSelectedAsDone(undoManager: undoManager)
            },
            unsubscribeSelected: {
                store.unsubscribeSelected(undoManager: undoManager)
            },
            resolveSelected: {
                store.resolveSelectedNotification(undoManager: undoManager)
            },
            markRepoRead: {
                guard let singleRepoItem else { return }
                store.requestMarkRepository(
                    accountId: singleRepoItem.accountId,
                    repoFullName: singleRepoItem.repoFullName,
                    asDone: false,
                    undoManager: undoManager
                )
            },
            markRepoDone: {
                guard let singleRepoItem else { return }
                store.requestMarkRepository(
                    accountId: singleRepoItem.accountId,
                    repoFullName: singleRepoItem.repoFullName,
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
