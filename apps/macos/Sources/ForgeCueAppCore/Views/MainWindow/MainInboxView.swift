import ForgeCueFFI
import SwiftUI

/// Full resizable pure SwiftUI 3-column Main Inbox Window modeled directly on macOS 27 Apple Mail
/// (`22_mail_switch-to-mail`, `04_mail_welcome`, `05_mail_search`, `18_mail`).
///
/// Key Apple macOS 27 fidelity guarantees:
/// - Detached floating Liquid Glass sidebar (`NavigationSplitView` + `.listStyle(.sidebar)`),
///   whisper-quiet accent icons with one intentional semantic highlight (orange for Review Requests).
/// - Toolbar title + dynamic subtitle (`12 notifications, 5 unread`), logical fused glass toolbar groups
///   (List controls, Selection Triage, Open/Copy), and trailing `.searchable(placement: .toolbar)`.
/// - Expanding Apple Mail Category Capsule Bar (`All`, `Reviews`, `Mentions`, `Checks & Alerts`, `Unread`)
///   and capsule SSO/error banners (`19_mail_reduce-junk-mail`).
public struct MainInboxView: View {
    @Bindable var store: AppStore
    @State private var isSearchPresented: Bool = false

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        NavigationSplitView {
            sidebar(lang: lang)
                .navigationSplitViewColumnWidth(min: 200, ideal: 230, max: 280)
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
        .onChange(of: store.searchFocusRequestToken) { _, _ in
            isSearchPresented = true
        }
        .toolbar {
            // Group 1: Inbox Sync, Filter & View Controls (`05_mail_search` cadence)
            ToolbarItemGroup(placement: .navigation) {
                Button {
                    Task { await store.refreshNow(force: true) }
                } label: {
                    Label(L10n.t("action.refresh", language: lang), systemImage: "arrow.clockwise")
                }
                .disabled(store.syncProgress.inProgress || store.snapshot.accounts.isEmpty)
                .help(L10n.t("action.refresh", language: lang))

                Menu {
                    Picker(
                        L10n.t("menu.group_by", language: lang),
                        selection: Binding(
                            get: { store.config.ui.groupBy },
                            set: { val in store.updateConfig { $0.ui.groupBy = val } }
                        )
                    ) {
                        Text(L10n.t("grouping.repository", language: lang)).tag("REPOSITORY")
                        Text(L10n.t("grouping.date", language: lang)).tag("DATE")
                    }

                    Divider()

                    Toggle(
                        L10n.t("menu.participating_only", language: lang),
                        isOn: Binding(
                            get: { store.config.settings.participating },
                            set: { _ in store.toggleParticipating() }
                        )
                    )

                    if store.snapshot.accounts.count > 1 {
                        Section(L10n.t("filters.accounts", language: lang)) {
                            ForEach(store.snapshot.accounts, id: \.id) { acct in
                                Toggle(
                                    "@\(acct.login) (\(PresentationMapping.displayHost(acct.hostname)))",
                                    isOn: Binding(
                                        get: { store.localAccountFilters.contains(acct.id) },
                                        set: { _ in store.toggleLocalAccountFilter(acct.id) }
                                    )
                                )
                            }
                        }
                    }

                    Divider()

                    Button(L10n.t("menu.manage_filters", language: lang)) {
                        store.openSettings(pane: .filters)
                    }

                    if store.hasActiveFilters {
                        Button(L10n.t("filters.clear_all", language: lang)) {
                            store.clearAllFilters()
                        }
                    }
                } label: {
                    Label(
                        L10n.t("nav.filters", language: lang),
                        systemImage: store.hasActiveFilters
                            ? "line.3.horizontal.decrease.circle.fill"
                            : "line.3.horizontal.decrease"
                    )
                    .foregroundStyle(store.hasActiveFilters ? Color.accentColor : Color.primary)
                }
                .help(L10n.t("nav.filters", language: lang))
            }

            // Group 2: Selected Notification Triage Actions (`04_mail_welcome` fused pill)
            ToolbarItemGroup(placement: .primaryAction) {
                let selected = store.selectedNotification
                let selectedAccount = selected.flatMap { store.account(for: $0.accountId) }

                Button {
                    store.markSelectedAsDone()
                } label: {
                    Label(L10n.t("action.mark_done", language: lang), systemImage: "checkmark.circle")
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

            // Group 3: Open / Copy Link
            ToolbarItemGroup(placement: .primaryAction) {
                Button {
                    store.openSelectedNotification()
                } label: {
                    Label(L10n.t("action.open_in_browser", language: lang), systemImage: "safari")
                }
                .disabled(store.selectedNotification == nil)
                .help(L10n.t("action.open_in_browser", language: lang))

                Button {
                    store.copySelectedNotificationLink()
                } label: {
                    Label(L10n.t("action.copy_link", language: lang), systemImage: "link")
                }
                .disabled(store.selectedNotification == nil)
                .help(L10n.t("action.copy_link", language: lang))
            }

            #if compiler(>=6.2)
            if #available(macOS 26.0, *) {
                ToolbarSpacer(.fixed, placement: .primaryAction)
            }
            #endif

            // Group 4: Overflow More Menu
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button {
                        Task { await store.markAllRead() }
                    } label: {
                        Label(L10n.t("action.mark_all_read", language: lang), systemImage: "checkmark.circle")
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

    // MARK: - Window Title

    private func currentWindowTitle(lang: AppLanguage) -> String {
        switch store.sidebarSelection {
        case .inbox: return L10n.t("nav.inbox", language: lang)
        case .unread: return L10n.t("sidebar.unread", language: lang)
        case .reviewRequests: return L10n.t("sidebar.review_requests", language: lang)
        case .mentions: return L10n.t("sidebar.mentions", language: lang)
        case .assigned: return L10n.t("sidebar.assigned", language: lang)
        case .account(let aid):
            return store.account(for: aid).map { "@\($0.login)" } ?? L10n.t("settings.pane.accounts", language: lang)
        case .repository(let repo):
            return repo
        }
    }

    // MARK: - Column 1: Whisper-Quiet Apple Mail Floating Sidebar

    private func sidebar(lang: AppLanguage) -> some View {
        List(selection: $store.sidebarSelection) {
            Section(L10n.t("sidebar.section.smart", language: lang)) {
                Label(L10n.t("nav.inbox", language: lang), systemImage: "tray")
                    .badge(Int(store.snapshot.totalCount))
                    .tag(SidebarDestination.inbox)

                Label(L10n.t("sidebar.unread", language: lang), systemImage: "envelope.badge")
                    .badge(Int(store.snapshot.unreadCount))
                    .tag(SidebarDestination.unread)

                Label {
                    Text(L10n.t("sidebar.review_requests", language: lang))
                } icon: {
                    Image(systemName: "arrow.triangle.pull")
                        .foregroundStyle(.orange)
                }
                .badge(store.reviewRequestsCount)
                .tag(SidebarDestination.reviewRequests)

                Label(L10n.t("sidebar.mentions", language: lang), systemImage: "at")
                    .badge(store.mentionsCount)
                    .tag(SidebarDestination.mentions)

                Label(L10n.t("sidebar.assigned", language: lang), systemImage: "person.badge.clock")
                    .badge(store.assignedCount)
                    .tag(SidebarDestination.assigned)
            }

            if !store.snapshot.accounts.isEmpty {
                Section(L10n.t("settings.pane.accounts", language: lang)) {
                    ForEach(store.snapshot.accounts, id: \.id) { account in
                        let bucket = store.snapshot.accountNotifications.first(where: { $0.accountId == account.id })
                        let hasIssue = bucket?.error != nil || bucket?.ssoRequired == true

                        Label {
                            VStack(alignment: .leading, spacing: 1) {
                                Text("@\(account.login)")
                                    .lineLimit(1)
                                Text(PresentationMapping.displayHost(account.hostname))
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                        } icon: {
                            Image(systemName: hasIssue
                                ? "exclamationmark.triangle.fill"
                                : PresentationMapping.forgeSymbol(account.forge))
                                .foregroundStyle(hasIssue ? Color.orange : Color.accentColor)
                        }
                        .badge(bucket?.notifications.count ?? 0)
                        .tag(SidebarDestination.account(account.id))
                    }
                }
            }

            let repos = store.availableRepositories
            if !repos.isEmpty {
                Section(L10n.t("sidebar.section.repositories", language: lang)) {
                    ForEach(repos, id: \.name) { entry in
                        Label(entry.name, systemImage: "folder")
                            .lineLimit(1)
                            .badge(entry.count)
                            .tag(SidebarDestination.repository(entry.name))
                    }
                }
            }
        }
        .listStyle(.sidebar)
    }

    // MARK: - Column 2: Apple Mail Category Bar + Notification List

    private func contentColumn(lang: AppLanguage) -> some View {
        VStack(spacing: 0) {
            if !store.snapshot.accounts.isEmpty && store.sidebarSelection == .inbox {
                MailCategoryPillBar(selection: $store.activeCategory, language: lang)
                    .padding(.horizontal, 12)
                    .padding(.top, 10)
                    .padding(.bottom, 8)
                Divider()
                    .opacity(0.45)
            }

            if store.needsSsoBanner {
                ContextualCapsuleBanner(
                    symbolName: "lock.shield.fill",
                    tint: .orange,
                    message: L10n.t("banner.sso_required", language: lang),
                    actionTitle: L10n.t("settings.pane.accounts", language: lang),
                    onAction: { store.openSettings(pane: .accounts) },
                    onDismiss: { store.dismissedSsoBanner = true }
                )
                .padding(.horizontal, 12)
                .padding(.bottom, 8)
            }

            if let err = store.lastErrorMessage {
                ContextualCapsuleBanner(
                    symbolName: "exclamationmark.triangle.fill",
                    tint: .red,
                    message: err,
                    onDismiss: { store.lastErrorMessage = nil }
                )
                .padding(.horizontal, 12)
                .padding(.bottom, 8)
            }

            listBody(lang: lang)
        }
    }

    @ViewBuilder
    private func listBody(lang: AppLanguage) -> some View {
        if store.snapshot.accounts.isEmpty {
            ContentUnavailableView {
                Label(L10n.t("empty.welcome.title", language: lang), systemImage: "bell.badge")
            } description: {
                Text(L10n.t("empty.welcome.subtitle", language: lang))
            } actions: {
                Button(L10n.t("accounts.add_button", language: lang)) {
                    store.presentAddAccountSheet(forge: "github", host: .mainWindow)
                }
                .buttonStyle(.borderedProminent)
            }
        } else if store.snapshot.status == "offline" && store.visibleNotifications.isEmpty {
            ContentUnavailableView {
                Label(L10n.errorTitle("OFFLINE", language: lang), systemImage: "wifi.slash")
            } description: {
                Text(L10n.errorDescription("OFFLINE", language: lang))
            } actions: {
                Button(L10n.t("action.retry", language: lang)) {
                    Task { await store.refreshNow(force: true) }
                }
            }
        } else if store.visibleNotifications.isEmpty {
            if store.hasActiveFilters || store.sidebarSelection != .inbox {
                ContentUnavailableView {
                    Label(L10n.t("empty.no_matches.title", language: lang), systemImage: "magnifyingglass")
                } description: {
                    Text(L10n.t("empty.no_matches.subtitle", language: lang))
                } actions: {
                    Button(L10n.t("filters.clear_all", language: lang)) {
                        store.clearAllFilters()
                    }
                }
            } else {
                ContentUnavailableView {
                    Label(L10n.t("empty.all_read.title", language: lang), systemImage: "checkmark.circle")
                } description: {
                    Text(L10n.t("empty.all_read.subtitle", language: lang))
                }
            }
        } else {
            let items = store.visibleNotifications
            List(selection: $store.selectedNotificationKey) {
                if store.config.ui.groupBy == "REPOSITORY" {
                    let repoOrder = orderedRepoNames(items)
                    let byRepo = Dictionary(grouping: items, by: \.repoFullName)
                    ForEach(repoOrder, id: \.self) { repoName in
                        let repoItems = byRepo[repoName] ?? []
                        Section {
                            ForEach(repoItems, id: \.compositeKey) { notif in
                                NotificationRowView(
                                    store: store,
                                    notification: notif,
                                    account: store.account(for: notif.accountId),
                                    actionFailure: store.actionFailure(for: notif.compositeKey),
                                    showInlineRepo: false,
                                    isCompactPopover: false,
                                    isSelected: store.selectedNotificationKey == notif.compositeKey
                                )
                                .tag(notif.compositeKey)
                            }
                        } header: {
                            HStack(spacing: 6) {
                                Text(repoName)
                                    .font(.subheadline.weight(.semibold))
                                    .foregroundStyle(.secondary)
                                Spacer()
                                Text("\(repoItems.count)")
                                    .font(.caption.monospacedDigit())
                                    .foregroundStyle(.tertiary)
                            }
                            .padding(.top, 4)
                        }
                    }
                } else {
                    ForEach(items, id: \.compositeKey) { notif in
                        NotificationRowView(
                            store: store,
                            notification: notif,
                            account: store.account(for: notif.accountId),
                            actionFailure: store.actionFailure(for: notif.compositeKey),
                            showInlineRepo: true,
                            isCompactPopover: false,
                            isSelected: store.selectedNotificationKey == notif.compositeKey
                        )
                        .tag(notif.compositeKey)
                    }
                }
            }
            .listStyle(.inset)
            .forgeCueScrollEdgeTop()
            .onKeyPress(.return) {
                if store.selectedNotification != nil {
                    store.openSelectedNotification()
                    return .handled
                }
                return .ignored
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

    private func orderedRepoNames(_ items: [FfiNotification]) -> [String] {
        var seen = Set<String>()
        var out: [String] = []
        for item in items where seen.insert(item.repoFullName).inserted {
            out.append(item.repoFullName)
        }
        return out
    }
}
