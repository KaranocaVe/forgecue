import ForgeCueFFI
import SwiftUI

/// Redesigned pure SwiftUI 3-column Main Inbox Window modeled on macOS 26/27 Apple Mail.
///
/// Key Apple HIG corrections over v0.3.1:
/// - Leading title + subtitle sit in their canonical position (no controls wedged before title).
/// - Clean customizable `.toolbar(id:)` with 3 distinct logical groups and `.menuIndicator(.hidden)`
///   (eliminating the 5-icon fused capsule and `••• v` double-caret).
/// - Removed redundant neon-blue `MailCategoryPillBar` so the list scrolls cleanly underneath
///   the floating Liquid Glass toolbar (`.scrollEdgeEffectStyle(.automatic)`).
/// - Native single-line Sidebar rows without hard-coded accent colors breaking inactive-window dimming.
public struct MainInboxView: View {
    @Bindable var store: AppStore
    @State private var isSearchPresented: Bool = false
    @State private var hoveredRepoSectionId: String?
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        NavigationSplitView {
            sidebar(lang: lang)
                .navigationSplitViewColumnWidth(min: 200, ideal: 228, max: 280)
        } content: {
            contentColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 320, ideal: 380, max: 520)
        } detail: {
            detailColumn(lang: lang)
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
        .toolbar {
            // Group 1: Sync & Filter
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
                    Label(
                        L10n.t("nav.filters", language: lang),
                        systemImage: store.hasActiveFilters
                            ? "line.3.horizontal.decrease.circle.fill"
                            : "line.3.horizontal.decrease"
                    )
                }
                .menuIndicator(.hidden)
                .help(L10n.t("nav.filters", language: lang))
            }

            #if compiler(>=6.2)
            if #available(macOS 26.0, *) {
                ToolbarSpacer(.fixed, placement: .primaryAction)
            }
            #endif

            // Group 2: Triage Actions (Selected Notification)
            ToolbarItemGroup(placement: .primaryAction) {
                let selected = store.selectedNotification
                let selectedAccount = selected.flatMap { store.account(for: $0.accountId) }

                Button {
                    store.markSelectedAsDone()
                } label: {
                    Label(L10n.t("action.mark_done", language: lang), systemImage: "checkmark")
                }
                .disabled(selected?.unread != true || selectedAccount?.capabilities.markAsDone != true)
                .help(L10n.t("action.mark_done", language: lang))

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
                ToolbarSpacer(.fixed, placement: .primaryAction)
            }
            #endif

            // Group 3: Canonical Open Action + Overflow More Menu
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
        .sheet(
            isPresented: Binding(
                get: { store.presentingAddAccountForge != nil && store.addAccountSheetHost == .mainWindow },
                set: { if !$0 { store.dismissAddAccountSheet() } }
            )
        ) {
            AddAccountSheet(
                store: store,
                initialForge: store.presentingAddAccountForge ?? "github"
            )
        }
        .onAppear {
            store.handleSurfaceFocused()
            if store.selectedNotificationKey == nil {
                store.selectedNotificationKey = store.visibleNotifications.first?.compositeKey
            }
        }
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
            return store.account(for: aid).map { "@\($0.login)" } ?? L10n.t("settings.pane.accounts", language: lang)
        case .container(_, let fullName):
            return fullName
        }
    }

    // MARK: - Column 1: Whisper-Quiet Native Floating Sidebar

    private func sidebar(lang: AppLanguage) -> some View {
        List(selection: $store.sidebarSelection) {
            Section(L10n.t("sidebar.section.favorites", language: lang)) {
                Label(L10n.t("nav.inbox", language: lang), systemImage: "tray")
                    .badge(Int(store.snapshot.totalCount))
                    .tag(SidebarDestination.inbox)

                Label(L10n.t("sidebar.unread", language: lang), systemImage: "envelope.badge")
                    .badge(Int(store.snapshot.unreadCount))
                    .tag(SidebarDestination.unread)

                Label(L10n.t("sidebar.review_requests", language: lang), systemImage: "eye")
                    .badge(store.reviewRequestsCount)
                    .tag(SidebarDestination.reviewRequests)

                Label(L10n.t("sidebar.mentions", language: lang), systemImage: "at")
                    .badge(store.mentionsCount)
                    .tag(SidebarDestination.mentions)

                Label(L10n.t("sidebar.alerts", language: lang), systemImage: "exclamationmark.shield")
                    .badge(store.alertsCount)
                    .tag(SidebarDestination.alerts)

                Label(L10n.t("sidebar.tasks", language: lang), systemImage: "checklist")
                    .badge(store.tasksCount)
                    .tag(SidebarDestination.tasks)

                Label(L10n.t("sidebar.feeds", language: lang), systemImage: "dot.radiowaves.up.forward")
                    .badge(store.feedsCount)
                    .tag(SidebarDestination.feeds)
            }

            if !store.snapshot.accounts.isEmpty {
                Section(L10n.t("settings.pane.accounts", language: lang)) {
                    ForEach(store.snapshot.accounts, id: \.id) { account in
                        let bucket = store.bucket(for: account.id)
                        let hasIssue = bucket?.error != nil || bucket?.ssoRequired == true

                        Label {
                            Text("@\(account.login)")
                                .lineLimit(1)
                        } icon: {
                            if hasIssue {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .foregroundStyle(.orange)
                            } else {
                                Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                            }
                        }
                        .help("@\(account.login) · \(PresentationMapping.displayHost(account.hostname))")
                        .badge(bucket?.notifications.count ?? 0)
                        .tag(SidebarDestination.account(account.id))
                    }
                }
            }

            let containers = store.availableContainers
            if !containers.isEmpty {
                Section(L10n.t("sidebar.section.containers", language: lang)) {
                    ForEach(containers, id: \.self) { entry in
                        Label(
                            entry.displayName,
                            systemImage: PresentationMapping.containerSymbol(entry.containerKind)
                        )
                        .lineLimit(1)
                        .help(entry.fullName)
                        .badge(Int(entry.totalCount))
                        .tag(SidebarDestination.container(accountId: entry.accountId, fullName: entry.fullName))
                    }
                }
            }
        }
        .listStyle(.sidebar)
    }

    // MARK: - Column 2: Pure Scroll-Under Notification List

    private func contentColumn(lang: AppLanguage) -> some View {
        ZStack(alignment: .bottom) {
            listBody(lang: lang)
                .safeAreaInset(edge: .top, spacing: 0) {
                    if store.needsSsoBanner || store.lastErrorMessage != nil || store.activeFilterCount > 0 {
                        VStack(spacing: 6) {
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

    private func activeFilterRibbon(lang: AppLanguage) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "line.3.horizontal.decrease.circle.fill")
                .foregroundStyle(Color.accentColor)
            Text(L10n.f("filters.active_summary", language: lang, store.activeFilterCount))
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
        .background {
            if reduceTransparency {
                Capsule().fill(Color(nsColor: .controlBackgroundColor))
            } else {
                Capsule().fill(.regularMaterial)
            }
        }
    }

    @ViewBuilder
    private func listBody(lang: AppLanguage) -> some View {
        if store.visibleNotifications.isEmpty {
            InboxEmptyStateView(
                store: store,
                language: lang,
                isFiltered: store.hasActiveFilters || store.sidebarSelection != .inbox,
                addAccountHost: .mainWindow
            )
        } else {
            List(selection: $store.selectedNotificationKey) {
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
            .listStyle(.inset)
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
            return section.repoFullName
        case "ACCOUNT":
            if let aid = section.accountId, let acct = store.account(for: aid) {
                return "@\(acct.login)"
            }
            return section.repoFullName
        default:
            return section.repoFullName
        }
    }

    private func mainRepoSectionHeader(section: RepoNotificationSection, lang: AppLanguage) -> some View {
        let account = section.accountId.flatMap { store.account(for: $0) }
        let hasUnread = section.unreadCount > 0
        let isHovered = (hoveredRepoSectionId == section.id)
        let supportsRepoActions = (section.groupBy == "REPOSITORY" && section.accountId != nil)

        return HStack(spacing: 6) {
            Text(sectionDisplayTitle(section, lang: lang))
                .font(.callout.weight(.semibold))
                .foregroundStyle(.secondary)
                .lineLimit(1)

            if let subtitle = section.subtitle, !subtitle.isEmpty, section.groupBy != "REPOSITORY" {
                Text("· \(subtitle)")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
                    .lineLimit(1)
            }

            Text("\(section.notifications.count)")
                .font(.caption.monospacedDigit())
                .foregroundStyle(.tertiary)

            Spacer(minLength: 6)

            if hasUnread, supportsRepoActions, let aid = section.accountId {
                HStack(spacing: 1) {
                    if account?.capabilities.markAsDone == true {
                        CompactHoverIconButton(
                            systemImage: "checkmark",
                            helpText: L10n.t("action.mark_repo_done", language: lang),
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
                        helpText: L10n.t("action.mark_repo_read", language: lang),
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
        .padding(.top, 4)
        .contentShape(Rectangle())
        .onHover { hovering in
            hoveredRepoSectionId = hovering ? section.id : (hoveredRepoSectionId == section.id ? nil : hoveredRepoSectionId)
        }
        .contextMenu {
            if hasUnread, supportsRepoActions, let aid = section.accountId {
                if account?.capabilities.markAsDone == true {
                    Button {
                        Task {
                            await store.markRepository(
                                accountId: aid,
                                repoFullName: section.repoFullName,
                                asDone: true
                            )
                        }
                    } label: {
                        Label(L10n.t("action.mark_repo_done", language: lang), systemImage: "checkmark")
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
                    Label(L10n.t("action.mark_repo_read", language: lang), systemImage: "envelope.open")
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
