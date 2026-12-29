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
    @State private var columnVisibility: NavigationSplitViewVisibility = {
        switch UserDefaults.standard.string(forKey: MainInboxView.splitVisibilityDefaultsKey) {
        case "doubleColumn": return .doubleColumn
        case "detailOnly": return .detailOnly
        default: return .all
        }
    }()
    @State private var isSearchPresented: Bool = false
    @State private var hoveredRepoSectionId: String?
    @State private var touchRevealedRepoSectionId: String?
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState
    @Environment(\.undoManager) private var undoManager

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
                let encoded: String = switch newValue {
                case .doubleColumn: "doubleColumn"
                case .detailOnly: "detailOnly"
                default: "all"
                }
                UserDefaults.standard.set(encoded, forKey: Self.splitVisibilityDefaultsKey)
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
                .navigationSplitViewColumnWidth(min: 210, ideal: 244, max: 296)
        } content: {
            contentColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 290, ideal: 382, max: 520)
                .toolbar {
                    contentToolbar(lang: lang)
                }
        } detail: {
            detailColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 340, ideal: 520)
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
                doneSemantics: singleAccount?.capabilities.doneSemantics,
                language: lang
            )
            let doneSymbol = L10n.doneActionSymbol(doneSemantics: singleAccount?.capabilities.doneSemantics)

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
        let doneLabel = L10n.doneActionLabel(doneSemantics: firstAccount?.capabilities.doneSemantics, language: lang)
        let doneSymbol = L10n.doneActionSymbol(doneSemantics: firstAccount?.capabilities.doneSemantics)

        let repoUnread = first.map { item in
            store.visibleNotifications.contains {
                $0.accountId == item.accountId && $0.repoFullName == item.repoFullName && $0.unread
            }
        } ?? false
        let repoAllowSafeDone = repoUnread
            && firstAccount?.capabilities.markAsDone == true
            && !PresentationMapping.isDestructiveDone(firstAccount)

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
            selectedRepoLabel: first.map { PresentationMapping.displayContainerName($0.repoFullName) },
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

    // MARK: - Dynamic Window Title & Scoped Search Prompt

    private func currentWindowTitle(lang: AppLanguage) -> String {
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

    // MARK: - Column 1: Apple Reminders / Passwords Smart Tile Sidebar

    private func sidebar(lang: AppLanguage) -> some View {
        let selectionBinding = Binding<SidebarDestination?>(
            get: {
                switch store.sidebarSelection {
                case .feeds, .account, .container:
                    return store.sidebarSelection
                case .inbox, .unread, .reviewRequests, .mentions, .alerts, .tasks:
                    return nil
                }
            },
            set: { newVal in
                guard let newVal, newVal != store.sidebarSelection else { return }
                DispatchQueue.main.async {
                    store.sidebarSelection = newVal
                }
            }
        )
        return List(selection: selectionBinding) {
            Section {
                LazyVGrid(
                    columns: [
                        GridItem(.flexible(), spacing: 8),
                        GridItem(.flexible(), spacing: 8),
                    ],
                    spacing: 8
                ) {
                    SidebarSmartTile(
                        title: L10n.t("nav.inbox", language: lang),
                        symbolName: "tray.fill",
                        tint: .blue,
                        count: Int(store.snapshot.totalCount),
                        isSelected: store.sidebarSelection == .inbox
                    ) {
                        store.sidebarSelection = .inbox
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.unread", language: lang),
                        symbolName: "envelope.badge.fill",
                        tint: .cyan,
                        count: Int(store.snapshot.unreadCount),
                        isSelected: store.sidebarSelection == .unread
                    ) {
                        store.sidebarSelection = .unread
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.reviews_short", language: lang),
                        symbolName: "eye.fill",
                        tint: .orange,
                        count: store.reviewRequestsCount,
                        isSelected: store.sidebarSelection == .reviewRequests
                    ) {
                        store.sidebarSelection = .reviewRequests
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.mentions", language: lang),
                        symbolName: "at",
                        tint: .indigo,
                        count: store.mentionsCount,
                        isSelected: store.sidebarSelection == .mentions
                    ) {
                        store.sidebarSelection = .mentions
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.alerts", language: lang),
                        symbolName: "exclamationmark.shield.fill",
                        tint: .red,
                        count: store.alertsCount,
                        isSelected: store.sidebarSelection == .alerts
                    ) {
                        store.sidebarSelection = .alerts
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.tasks", language: lang),
                        symbolName: "checklist",
                        tint: .teal,
                        count: store.tasksCount,
                        isSelected: store.sidebarSelection == .tasks
                    ) {
                        store.sidebarSelection = .tasks
                    }
                }
                .listRowInsets(EdgeInsets(top: 6, leading: 0, bottom: 6, trailing: 0))
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)

                HStack(spacing: 8) {
                    SidebarSymbolIcon(
                        symbolName: "dot.radiowaves.up.forward",
                        tint: .green
                    )
                    Text(L10n.t("sidebar.feeds", language: lang))
                        .lineLimit(1)
                }
                .badge(store.feedsCount)
                .tag(SidebarDestination.feeds)
            }

            if !store.snapshot.accounts.isEmpty {
                Section(L10n.t("settings.pane.accounts", language: lang)) {
                    ForEach(store.snapshot.accounts, id: \.id) { account in
                        let bucket = store.bucket(for: account.id)
                        let hasIssue = bucket?.error != nil || bucket?.ssoRequired == true
                        let handle = PresentationMapping.displayAccountHandle(account)
                        let badgeCount = store.perAccountUnreadById[account.id]
                            ?? store.facetCounts.accounts[account.id]
                            ?? 0

                        HStack(spacing: 8) {
                            SidebarSymbolIcon(
                                symbolName: hasIssue
                                    ? "exclamationmark.triangle.fill"
                                    : PresentationMapping.forgeSymbol(account.forge),
                                tint: hasIssue ? .orange : PresentationMapping.forgeTint(account.forge)
                            )
                            Text(handle)
                                .lineLimit(1)
                        }
                        .help("\(handle) · \(PresentationMapping.displayHost(account.hostname, forge: account.forge))")
                        .badge(badgeCount)
                        .tag(SidebarDestination.account(account.id))
                    }
                }
            }

            let containers = store.availableContainers
            if !containers.isEmpty {
                Section(L10n.t("sidebar.section.containers", language: lang)) {
                    ForEach(containers, id: \.stableId) { entry in
                        HStack(spacing: 8) {
                            SidebarSymbolIcon(
                                symbolName: PresentationMapping.containerSymbol(entry.containerKind),
                                tint: nil
                            )
                            Text(PresentationMapping.displayContainerName(entry.displayName))
                                .lineLimit(1)
                                .truncationMode(.tail)
                        }
                        .help(PresentationMapping.displayContainerName(entry.fullName))
                        .badge(Int(entry.unreadCount))
                        .tag(SidebarDestination.container(accountId: entry.accountId, fullName: entry.fullName))
                    }
                }
            }
        }
        // Stable sidebar `List` identity (never torn down when containers update during sync).
        .listStyle(.sidebar)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .forgeCueScrollEdge(.top, soft: true)
    }

    // MARK: - Column 2: Apple Mail + Reminders Notification List

    private var selectedAccountError: (account: FfiAccount, error: FfiErrorInfo)? {
        guard case .account(let aid) = store.sidebarSelection,
              let acct = store.account(for: aid),
              let err = store.bucket(for: aid)?.error
        else { return nil }
        return (acct, err)
    }

    private func contentColumn(lang: AppLanguage) -> some View {
        ZStack(alignment: .bottom) {
            listBody(lang: lang)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .safeAreaInset(edge: .top, spacing: 0) {
                    let hasAccountErr = selectedAccountError != nil && !store.visibleNotifications.isEmpty
                    if store.needsSsoBanner || store.lastErrorMessage != nil || store.activeFilterCount > 0 || hasAccountErr {
                        VStack(spacing: 6) {
                            if let acctErr = selectedAccountError, !store.visibleNotifications.isEmpty {
                                accountInlineErrorRibbon(account: acctErr.account, error: acctErr.error, lang: lang)
                            }
                            if store.activeFilterCount > 0 {
                                activeFilterRibbon(lang: lang)
                            }
                            if store.needsSsoBanner || store.lastErrorMessage != nil {
                                InboxBannerStack(store: store, language: lang, compact: true)
                            }
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                    }
                }
                .forgeCueScrollEdge(.top)

            if let toast = store.transientToast {
                TransientToastPill(
                    toast: toast,
                    language: lang,
                    onGlassSurface: false,
                    onUndo: { id in store.undoPendingCommit(id: id) },
                    onDismiss: { store.dismissTransientStatus() }
                )
                .padding(.bottom, 14)
            }
        }
    }

    private func accountInlineErrorRibbon(account: FfiAccount, error: FfiErrorInfo, lang: AppLanguage) -> some View {
        let shape = RoundedRectangle(cornerRadius: 10, style: .continuous)
        return HStack(spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.callout.weight(.semibold))
                .foregroundStyle(
                    colorScheme == .light
                        ? Color.orange.mix(with: .black, by: 0.12)
                        : Color.orange.mix(with: .white, by: 0.14)
                )
                .accessibilityHidden(true)
            Text("\(L10n.errorTitle(error.kind, language: lang)): \(L10n.errorDescription(error.kind, language: lang))")
                .font(.callout)
                .foregroundStyle(.primary)
                .lineLimit(2)
            Spacer(minLength: 4)
            if error.kind == "BAD_CREDENTIALS" || error.kind == "MISSING_SCOPES" {
                Button(L10n.t("accounts.reauthenticate", language: lang)) {
                    store.presentAddAccountSheet(
                        forge: account.forge,
                        hostname: account.hostname,
                        host: .settings
                    )
                }
                .controlSize(.small)
            } else {
                Button(L10n.t("action.retry", language: lang)) {
                    Task { await store.refreshNow(force: true) }
                }
                .controlSize(.small)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .background(Color.orange.opacity(colorScheme == .dark ? 0.20 : 0.11), in: shape)
        .overlay(
            shape.strokeBorder(
                Color.orange.opacity(contrast == .increased ? 0.65 : (colorScheme == .dark ? 0.36 : 0.28)),
                lineWidth: contrast == .increased ? 1 : 0.5
            )
        )
    }

    /// Standard inline material ribbon (avoids stacking a Liquid Glass capsule right under the toolbar).
    private func activeFilterRibbon(lang: AppLanguage) -> some View {
        let shape = RoundedRectangle(cornerRadius: 10, style: .continuous)
        return HStack(spacing: 8) {
            Image(systemName: "line.3.horizontal.decrease.circle.fill")
                .foregroundStyle(Color.accentColor)
                .accessibilityHidden(true)
            Text(L10n.plural("filters.active_summary", count: store.activeFilterCount, language: lang))
                .font(.callout.weight(.medium))
                .foregroundStyle(.primary)
            Spacer()
            Button(L10n.t("filters.clear_all_ellipsis", language: lang)) {
                store.requestClearAllFilters(host: .mainWindow, undoManager: undoManager)
            }
            .controlSize(.small)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(
            reduceTransparency
                ? AnyShapeStyle(Color(nsColor: .controlBackgroundColor))
                : AnyShapeStyle(.regularMaterial),
            in: shape
        )
        .overlay(
            shape.strokeBorder(
                Color.primary.opacity(contrast == .increased ? 0.42 : (colorScheme == .dark ? 0.14 : 0.10)),
                lineWidth: contrast == .increased ? 1 : 0.5
            )
        )
    }

    @ViewBuilder
    private func listBody(lang: AppLanguage) -> some View {
        if store.visibleNotifications.isEmpty {
            if let acctErr = selectedAccountError {
                ContentUnavailableView {
                    Label(L10n.errorTitle(acctErr.error.kind, language: lang), systemImage: "exclamationmark.triangle")
                } description: {
                    Text(L10n.errorDescription(acctErr.error.kind, language: lang))
                } actions: {
                    if acctErr.error.kind == "BAD_CREDENTIALS" || acctErr.error.kind == "MISSING_SCOPES" {
                        Button(L10n.t("accounts.reauthenticate", language: lang)) {
                            store.presentAddAccountSheet(
                                forge: acctErr.account.forge,
                                hostname: acctErr.account.hostname,
                                host: .settings
                            )
                        }
                        .buttonStyle(.borderedProminent)
                    } else {
                        Button(L10n.t("action.retry", language: lang)) {
                            Task { await store.refreshNow(force: true) }
                        }
                    }
                }
            } else {
                InboxEmptyStateView(
                    store: store,
                    language: lang,
                    searchQuery: store.mainSearchText,
                    isFiltered: store.activeFilterCount > 0 || store.activeCategory != .all,
                    addAccountHost: .mainWindow,
                    confirmationHost: .mainWindow,
                    emptyDestinationTitle: store.sidebarSelection == .inbox ? nil : currentWindowTitle(lang: lang),
                    onClearSearch: {
                        store.clearMainSearchOnly()
                        isSearchPresented = false
                        NSApp.keyWindow?.makeFirstResponder(nil)
                    }
                )
            }
        } else {
            ScrollViewReader { proxy in
                List(selection: $store.selectedNotificationKeys) {
                    if store.config.ui.groupBy != "DATE" {
                        ForEach(store.groupedVisibleSections) { section in
                            Section {
                                ForEach(section.notifications, id: \.compositeKey) { notif in
                                    MailNotificationRowView(
                                        store: store,
                                        notification: notif,
                                        account: store.account(for: notif.accountId),
                                        actionFailure: store.actionFailure(for: notif.compositeKey),
                                        showInlineRepo: section.groupBy != "REPOSITORY"
                                    )
                                    .id(notif.compositeKey)
                                    .tag(notif.compositeKey)
                                }
                            } header: {
                                mainRepoSectionHeader(section: section, lang: lang)
                            }
                            .listSectionSeparator(.hidden)
                        }
                    } else {
                        ForEach(store.visibleNotifications, id: \.compositeKey) { notif in
                            MailNotificationRowView(
                                store: store,
                                notification: notif,
                                account: store.account(for: notif.accountId),
                                actionFailure: store.actionFailure(for: notif.compositeKey),
                                showInlineRepo: true
                            )
                            .id(notif.compositeKey)
                            .tag(notif.compositeKey)
                        }
                    }
                }
                // Only swap `NSTableView` structure when toggling flat DATE vs sectioned list;
                // never tear down scroll position or focus on sync, triage, or search typing.
                .id(store.config.ui.groupBy == "DATE")
                .listStyle(.inset)
                .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
                .contextMenu(forSelectionType: String.self) { keys in
                    listSelectionContextMenu(keys: keys, lang: lang)
                } primaryAction: { keys in
                    let items = store.notifications(forKeys: keys)
                    store.openNotifications(items)
                }
                .onDeleteCommand {
                    store.markSelectedAsDone(undoManager: undoManager)
                }
                .onKeyPress(.return) {
                    guard !store.selectedNotifications.isEmpty else { return .ignored }
                    store.openSelectedNotification()
                    return .handled
                }
                .onChange(of: store.selectedNotificationKeys) { _, newKeys in
                    if newKeys.count == 1, let key = newKeys.first {
                        proxy.scrollTo(key)
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func listSelectionContextMenu(keys: Set<String>, lang: AppLanguage) -> some View {
        let items = store.notifications(forKeys: keys)
        if !items.isEmpty {
            let isBatch = items.count > 1
            let single = items.count == 1 ? items[0] : nil
            let singleAccount = single.flatMap { store.account(for: $0.accountId) }
            let unreadItems = items.filter(\.unread)
            let safeDoneItems = items.filter {
                let acct = store.account(for: $0.accountId)
                return PresentationMapping.canMarkAsDone($0, account: acct) && !PresentationMapping.isDestructiveDone(acct)
            }
            let destructiveItems = items.filter {
                let acct = store.account(for: $0.accountId)
                return PresentationMapping.canMarkAsDone($0, account: acct) && PresentationMapping.isDestructiveDone(acct)
            }
            let unsubItems = items.filter { store.account(for: $0.accountId)?.capabilities.unsubscribeThread == true }
            let resolveItems = items.filter { store.account(for: $0.accountId)?.capabilities.remoteResolve == true }

            Button {
                store.openNotifications(items)
            } label: {
                Label(
                    isBatch
                        ? L10n.plural("action.open_count_in_browser", count: items.count, language: lang)
                        : L10n.t("action.open_in_browser", language: lang),
                    systemImage: "arrow.up.right.square"
                )
            }

            Button {
                store.copyShareableLinks(items)
            } label: {
                Label(
                    L10n.t(isBatch ? "action.copy_links" : "action.copy_link", language: lang),
                    systemImage: "link"
                )
            }

            if let single, let shareUrl = NotificationTransferItem(notification: single).url {
                ShareLink(item: shareUrl, subject: Text(single.title)) {
                    Label(L10n.t("action.share", language: lang), systemImage: "square.and.arrow.up")
                }
            }

            if !unreadItems.isEmpty || !safeDoneItems.isEmpty || !resolveItems.isEmpty {
                Divider()
            }

            if !unreadItems.isEmpty {
                Button {
                    store.markNotificationsAsRead(unreadItems)
                } label: {
                    Label(
                        isBatch
                            ? L10n.plural("action.mark_read_count", count: unreadItems.count, language: lang)
                            : L10n.t("action.mark_read", language: lang),
                        systemImage: "envelope.open"
                    )
                }
            }

            if !safeDoneItems.isEmpty {
                Button {
                    store.requestMarkNotificationsAsDone(safeDoneItems, host: .mainWindow, undoManager: undoManager)
                } label: {
                    Label(
                        isBatch
                            ? L10n.plural("action.mark_done_count", count: safeDoneItems.count, language: lang)
                            : L10n.doneActionLabel(doneSemantics: singleAccount?.capabilities.doneSemantics, language: lang),
                        systemImage: L10n.doneActionSymbol(doneSemantics: singleAccount?.capabilities.doneSemantics)
                    )
                }
            }

            if !resolveItems.isEmpty {
                Button {
                    store.requestResolveNotifications(resolveItems, undoManager: undoManager)
                } label: {
                    Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
                }
            }

            if !unsubItems.isEmpty || !destructiveItems.isEmpty {
                Divider()

                if !unsubItems.isEmpty {
                    Button(role: .destructive) {
                        store.requestUnsubscribeNotifications(unsubItems, undoManager: undoManager)
                    } label: {
                        Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                    }
                }

                if !destructiveItems.isEmpty {
                    Button(role: .destructive) {
                        store.requestMarkNotificationsAsDone(destructiveItems, host: .mainWindow, undoManager: undoManager)
                    } label: {
                        Label(
                            L10n.doneActionLabel(doneSemantics: "delete_remote", language: lang),
                            systemImage: "trash"
                        )
                    }
                }
            }
        }
    }

    private func sectionDisplayTitle(_ section: RepoNotificationSection, lang: AppLanguage) -> String {
        switch section.groupBy {
        case "URGENCY":
            return L10n.urgencyLabel(section.repoFullName, language: lang)
        case "SOURCE_CATEGORY":
            if let cat = section.sourceCategory {
                return L10n.sourceCategoryTitle(cat, language: lang)
            }
            return PresentationMapping.displayContainerName(section.repoFullName)
        case "ACCOUNT":
            if let aid = section.accountId, let acct = store.account(for: aid) {
                return PresentationMapping.displayAccountHandle(acct)
            }
            return PresentationMapping.displayContainerName(section.repoFullName)
        default:
            return PresentationMapping.displayContainerName(section.repoFullName)
        }
    }

    private func mainRepoSectionHeader(section: RepoNotificationSection, lang: AppLanguage) -> some View {
        let account = section.accountId.flatMap { store.account(for: $0) }
        let hasUnread = section.unreadCount > 0
        let isRevealed = (hoveredRepoSectionId == section.id) || (touchRevealedRepoSectionId == section.id)
        let supportsRepoActions = (section.groupBy == "REPOSITORY" && section.accountId != nil)
        let allowSafeBulkDone = account?.capabilities.markAsDone == true && !PresentationMapping.isDestructiveDone(account)
        let bulkDoneKey = account?.capabilities.doneSemantics == "local_dismiss"
            ? "action.mark_group_dismiss"
            : "action.mark_group_done"
        let bulkDoneSymbol = L10n.doneActionSymbol(doneSemantics: account?.capabilities.doneSemantics)
        let repoInFlight = section.accountId.map { store.inFlightRepoKeys.contains("\($0):\(section.repoFullName)") } ?? false

        return HStack(spacing: 6) {
            Text(sectionDisplayTitle(section, lang: lang))
                .font(.callout.weight(.semibold))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.tail)

            if let subtitle = section.subtitle, !subtitle.isEmpty, section.groupBy != "REPOSITORY" {
                Text("· \(subtitle)")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
                    .lineLimit(1)
            }

            Text("\(section.notifications.count)")
                .font(.caption.weight(.medium).monospacedDigit())
                .foregroundStyle(.tertiary)

            Spacer(minLength: 6)

            if hasUnread, supportsRepoActions, let aid = section.accountId {
                HStack(spacing: 2) {
                    if allowSafeBulkDone {
                        CompactHoverIconButton(
                            systemImage: bulkDoneSymbol,
                            helpText: L10n.t("tooltip.mark_group_done", language: lang),
                            accessibilityLabel: L10n.t(bulkDoneKey, language: lang),
                            symbolSize: 11.5,
                            symbolWeight: .semibold,
                            isDisabled: repoInFlight
                        ) {
                            store.requestMarkRepository(
                                accountId: aid,
                                repoFullName: section.repoFullName,
                                asDone: true,
                                undoManager: undoManager
                            )
                        }
                    }

                    CompactHoverIconButton(
                        systemImage: "envelope.open",
                        helpText: L10n.t("tooltip.mark_group_read", language: lang),
                        accessibilityLabel: L10n.t("action.mark_group_read", language: lang),
                        symbolSize: 11.5,
                        isDisabled: repoInFlight
                    ) {
                        store.requestMarkRepository(
                            accountId: aid,
                            repoFullName: section.repoFullName,
                            asDone: false,
                            undoManager: undoManager
                        )
                    }
                }
                .opacity(isRevealed ? 1.0 : 0.0)
                // Critical touch & pointer safety: invisible buttons must NEVER be hit-testable (`pointing-devices.md`).
                .allowsHitTesting(isRevealed)
                .accessibilityHidden(!isRevealed)
            }
        }
        .padding(.top, 6)
        .padding(.bottom, 2)
        .padding(.horizontal, 2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .onHover { hovering in
            hoveredRepoSectionId = hovering ? section.id : (hoveredRepoSectionId == section.id ? nil : hoveredRepoSectionId)
        }
        .onTapGesture {
            guard hasUnread, supportsRepoActions else { return }
            touchRevealedRepoSectionId = (touchRevealedRepoSectionId == section.id) ? nil : section.id
        }
        .contextMenu {
            if hasUnread, supportsRepoActions, let aid = section.accountId {
                if allowSafeBulkDone {
                    Button {
                        store.requestMarkRepository(
                            accountId: aid,
                            repoFullName: section.repoFullName,
                            asDone: true,
                            undoManager: undoManager
                        )
                    } label: {
                        Label(L10n.t(bulkDoneKey, language: lang), systemImage: bulkDoneSymbol)
                    }
                }

                Button {
                    store.requestMarkRepository(
                        accountId: aid,
                        repoFullName: section.repoFullName,
                        asDone: false,
                        undoManager: undoManager
                    )
                } label: {
                    Label(L10n.t("action.mark_group_read", language: lang), systemImage: "envelope.open")
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
        .accessibilityAction(named: Text(L10n.t("action.mark_group_read", language: lang))) {
            guard hasUnread, supportsRepoActions, let aid = section.accountId else { return }
            store.requestMarkRepository(accountId: aid, repoFullName: section.repoFullName, asDone: false, undoManager: undoManager)
        }
    }

    // MARK: - Column 3: Detail Reader / Multi-Selection Summary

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

/// Calm native macOS sidebar SF Symbol (18pt aligned column, zero heavy color blocks).
private struct SidebarSymbolIcon: View {
    let symbolName: String
    let tint: Color?

    @Environment(\.backgroundProminence) private var backgroundProminence

    var body: some View {
        let isProminent = (backgroundProminence == .increased)

        Image(systemName: symbolName)
            .font(.callout.weight(.medium))
            .foregroundStyle(
                isProminent
                    ? AnyShapeStyle(Color(nsColor: .alternateSelectedControlTextColor))
                    : (tint.map { AnyShapeStyle($0) } ?? AnyShapeStyle(.secondary))
            )
            .frame(width: 18, height: 18, alignment: .center)
            .accessibilityHidden(true)
    }
}
