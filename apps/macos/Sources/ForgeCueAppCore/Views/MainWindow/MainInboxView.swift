import ForgeCueFFI
import SwiftUI

/// Native macOS 26/27 3-column Main Inbox Window modeled directly on Apple Reminders,
/// Apple Passwords, and Apple Mail:
/// - Column 1: 2×3 Reminders/Passwords Smart Tile Grid (`Inbox`, `Unread`, `Reviews`, `Mentions`,
///   `Assigned`, `Alerts`) above Reminders-style `Accounts` and `Repositories` lists with solid
///   circular icons.
/// - Column 2: Clean Apple Mail list with bold Reminders-style repository section headers,
///   separated floating Liquid Glass toolbar, and zero metadata truncation.
/// - Column 3: Apple Passwords-style centered Hero Detail Reader with borderless soft grouped cards.
public struct MainInboxView: View {
    @Bindable var store: AppStore
    @State private var isSearchPresented: Bool = false
    @State private var hoveredRepoSectionId: String?
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        NavigationSplitView {
            sidebar(lang: lang)
                .navigationSplitViewColumnWidth(min: 220, ideal: 246, max: 296)
        } content: {
            contentColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 318, ideal: 388, max: 520)
                .toolbar {
                    ToolbarItemGroup(placement: .primaryAction) {
                        Button {
                            Task { await store.refreshNow(force: true) }
                        } label: {
                            Label(L10n.t("action.refresh", language: lang), systemImage: "arrow.clockwise")
                        }
                        .disabled(store.syncProgress.inProgress || store.snapshot.accounts.isEmpty)
                        .help(L10n.t("action.refresh", language: lang))

                        Menu {
                            InboxFilterMenuContent(store: store, language: lang)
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
                        .help(L10n.t("nav.filters", language: lang))
                    }
                }
        } detail: {
            detailColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 382, ideal: 526)
                .toolbar {
                    ToolbarItemGroup(placement: .primaryAction) {
                        let selected = store.selectedNotification
                        let selectedAccount = selected.flatMap { store.account(for: $0.accountId) }
                        let canDone = selected.map { PresentationMapping.canMarkAsDone($0, account: selectedAccount) } ?? false
                        let doneLabel = L10n.doneActionLabel(doneSemantics: selectedAccount?.capabilities.doneSemantics, language: lang)
                        let doneSymbol = L10n.doneActionSymbol(doneSemantics: selectedAccount?.capabilities.doneSemantics)

                        Button {
                            store.markSelectedAsDone()
                        } label: {
                            Label(doneLabel, systemImage: doneSymbol)
                        }
                        .disabled(!canDone)
                        .help(doneLabel)

                        Button {
                            store.markSelectedAsRead()
                        } label: {
                            Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open")
                        }
                        .disabled(selected?.unread != true)
                        .help(L10n.t("action.mark_read", language: lang))

                        Button {
                            store.unsubscribeSelected()
                        } label: {
                            Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                        }
                        .disabled(selected == nil || selectedAccount?.capabilities.unsubscribeThread != true)
                        .help(L10n.t("action.unsubscribe", language: lang))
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
                        .disabled(store.selectedNotification == nil)
                        .help(L10n.t("action.open_in_browser", language: lang))

                        Menu {
                            if let selected = store.selectedNotification,
                               store.account(for: selected.accountId)?.capabilities.remoteResolve == true
                            {
                                Button {
                                    store.resolveSelectedNotification()
                                } label: {
                                    Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
                                }
                                Divider()
                            }

                            Button {
                                store.copySelectedNotificationLink()
                            } label: {
                                Label(L10n.t("action.copy_link", language: lang), systemImage: "link")
                            }
                            .disabled(store.selectedNotification == nil)

                            Button {
                                Task { await store.markAllRead() }
                            } label: {
                                Label(L10n.t("action.mark_all_read", language: lang), systemImage: "envelope.open")
                            }
                            .disabled(store.snapshot.unreadCount == 0)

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
                        .help(L10n.t("menu.more", language: lang))
                    }
                }
        }
        .navigationTitle(currentWindowTitle(lang: lang))
        .navigationSubtitle(store.currentWindowSubtitle(language: lang))
        .searchable(
            text: $store.searchText,
            isPresented: $isSearchPresented,
            placement: .toolbar,
            prompt: L10n.t("search.placeholder", language: lang)
        )
        .focusedSceneValue(\.focusSearchAction) {
            isSearchPresented = true
        }
        .onChange(of: store.searchFocusRequestToken) { _, _ in
            isSearchPresented = true
        }
        .sheet(
            isPresented: Binding(
                get: { store.presentingAddAccountForge != nil && store.addAccountSheetHost == .mainWindow },
                set: { if !$0 { store.dismissAddAccountSheet() } }
            )
        ) {
            AddAccountSheet(
                store: store,
                initialForge: store.presentingAddAccountForge ?? "github",
                initialHostname: store.presentingAddAccountHostname
            )
        }
        .alert(
            L10n.t("alert.delete_remote.title", language: lang),
            isPresented: Binding(
                get: { store.pendingRemoteDelete != nil },
                set: { if !$0 { store.pendingRemoteDelete = nil } }
            ),
            presenting: store.pendingRemoteDelete
        ) { _ in
            Button(L10n.t("action.cancel", language: lang), role: .cancel) {
                store.pendingRemoteDelete = nil
            }
            Button(L10n.t("alert.delete_remote.confirm", language: lang), role: .destructive) {
                Task { await store.confirmPendingRemoteDelete() }
            }
        } message: { pending in
            Text(L10n.f("alert.delete_remote.message", language: lang, pending.displayTitle))
        }
        .onAppear {
            store.handleSurfaceFocused()
            if store.selectedNotificationKey == nil {
                store.selectedNotificationKey = store.visibleNotifications.first?.compositeKey
            }
        }
        .frame(minWidth: 960, minHeight: 560)
    }

    // MARK: - Dynamic Window Title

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
            // 2×3 Smart Tile Grid modeled directly on macOS 26/27 Reminders & Passwords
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
        .id(SidebarStructureIdentity(
            accountIds: store.snapshot.accounts.map(\.id),
            containerIds: store.availableContainers.map(\.stableId)
        ))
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

            if let message = store.transientStatusMessage {
                TransientToastPill(message: message)
                    .padding(.bottom, 14)
                    .transition(.opacity)
            }
        }
    }

    private func accountInlineErrorRibbon(account: FfiAccount, error: FfiErrorInfo, lang: AppLanguage) -> some View {
        let shape = RoundedRectangle(cornerRadius: 10, style: .continuous)
        return HStack(spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(
                    colorScheme == .light
                        ? Color.orange.mix(with: .black, by: 0.12)
                        : Color.orange.mix(with: .white, by: 0.14)
                )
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

    private func activeFilterRibbon(lang: AppLanguage) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "line.3.horizontal.decrease.circle.fill")
                .foregroundStyle(Color.accentColor)
            Text(L10n.plural("filters.active_summary", count: store.activeFilterCount, language: lang))
                .font(.callout.weight(.medium))
                .foregroundStyle(.primary)
            Spacer()
            Button(L10n.t("filters.clear_all", language: lang)) {
                store.clearAllFilters()
            }
            .controlSize(.small)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .forgeCueGlassCapsule(
            interactive: false,
            reduceTransparency: reduceTransparency,
            increasedContrast: contrast == .increased,
            colorScheme: colorScheme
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
                    isFiltered: store.hasActiveFilters,
                    addAccountHost: .mainWindow
                )
            }
        } else {
            let currentListId = MainListQueryIdentity(
                groupBy: store.config.ui.groupBy,
                sidebar: store.sidebarSelection,
                category: store.activeCategory,
                search: store.searchText.trimmingCharacters(in: .whitespacesAndNewlines),
                localAccountFilters: store.localAccountFilters,
                portableFilters: store.config.filters,
                sectionKeys: store.groupedVisibleSections.map(\.id)
            )
            let notifSelectionBinding = Binding<String?>(
                get: { store.selectedNotificationKey },
                set: { newVal in
                    guard newVal != store.selectedNotificationKey else { return }
                    // Ignore spurious `nil` selection callbacks emitted by AppKit while tearing down
                    // a previous `List` instance on `currentListId` transitions.
                    if newVal == nil,
                       let existing = store.selectedNotificationKey,
                       store.visibleNotifications.contains(where: { $0.compositeKey == existing })
                    {
                        return
                    }
                    store.selectedNotificationKey = newVal
                }
            )
            List(selection: notifSelectionBinding) {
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
                        .tag(notif.compositeKey)
                    }
                }
            }
            .id(currentListId)
            .listStyle(.inset)
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            .onKeyPress(.return) {
                if store.selectedNotification != nil {
                    store.openSelectedNotification()
                    return .handled
                }
                return .ignored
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
        let isHovered = (hoveredRepoSectionId == section.id)
        let supportsRepoActions = (section.groupBy == "REPOSITORY" && section.accountId != nil)
        let allowSafeBulkDone = account?.capabilities.markAsDone == true && !PresentationMapping.isDestructiveDone(account)
        let bulkDoneKey = account?.capabilities.doneSemantics == "local_dismiss"
            ? "action.mark_group_dismiss"
            : "action.mark_group_done"
        let bulkDoneSymbol = L10n.doneActionSymbol(doneSemantics: account?.capabilities.doneSemantics)

        return HStack(spacing: 6) {
            Text(sectionDisplayTitle(section, lang: lang))
                .font(.system(size: 12.5, weight: .semibold))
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
                HStack(spacing: 1) {
                    if allowSafeBulkDone {
                        CompactHoverIconButton(
                            systemImage: bulkDoneSymbol,
                            helpText: L10n.t(bulkDoneKey, language: lang),
                            symbolSize: 11.5,
                            symbolWeight: .semibold
                        ) {
                            Task {
                                await store.markRepository(
                                    accountId: aid,
                                    repoFullName: section.repoFullName,
                                    asDone: true
                                )
                            }
                        }
                    }

                    CompactHoverIconButton(
                        systemImage: "envelope.open",
                        helpText: L10n.t("action.mark_group_read", language: lang),
                        symbolSize: 11.5
                    ) {
                        Task {
                            await store.markRepository(
                                accountId: aid,
                                repoFullName: section.repoFullName,
                                asDone: false
                            )
                        }
                    }
                }
                .opacity(isHovered ? 1.0 : 0.0)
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
        .contextMenu {
            if hasUnread, supportsRepoActions, let aid = section.accountId {
                if allowSafeBulkDone {
                    Button {
                        Task {
                            await store.markRepository(
                                accountId: aid,
                                repoFullName: section.repoFullName,
                                asDone: true
                            )
                        }
                    } label: {
                        Label(L10n.t(bulkDoneKey, language: lang), systemImage: bulkDoneSymbol)
                    }
                }

                Button {
                    Task {
                        await store.markRepository(
                            accountId: aid,
                            repoFullName: section.repoFullName,
                            asDone: false
                        )
                    }
                } label: {
                    Label(L10n.t("action.mark_group_read", language: lang), systemImage: "envelope.open")
                }
            }
        }
    }

    // MARK: - Column 3: Detail Reader

    @ViewBuilder
    private func detailColumn(lang: AppLanguage) -> some View {
        if let selected = store.selectedNotification {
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

private struct SidebarStructureIdentity: Hashable {
    let accountIds: [String]
    let containerIds: [String]
}

/// Query-context identity for the Main Window notification `List` so switching grouping modes,
/// sidebar destinations, search queries, or filters mounts a clean `NSTableView` instead of
/// triggering AppKit's `OutlineListCoordinator.diffRows` `_cacheRowSpansInRange:` reentrancy.
private struct MainListQueryIdentity: Hashable {
    let groupBy: String
    let sidebar: SidebarDestination
    let category: InboxCategory
    let search: String
    let localAccountFilters: [String]
    let portableFilters: PortableFiltersModel
    let sectionKeys: [String]
}

/// Calm native macOS sidebar SF Symbol (18pt aligned column, zero heavy color blocks).
private struct SidebarSymbolIcon: View {
    let symbolName: String
    let tint: Color?

    @Environment(\.backgroundProminence) private var backgroundProminence

    var body: some View {
        let isProminent = (backgroundProminence == .increased)

        Image(systemName: symbolName)
            .font(.system(size: 13.5, weight: .medium))
            .foregroundStyle(isProminent ? AnyShapeStyle(.primary) : (tint.map { AnyShapeStyle($0) } ?? AnyShapeStyle(.secondary)))
            .frame(width: 18, height: 18, alignment: .center)
            .accessibilityHidden(true)
    }
}
