import ForgeCueFFI
import SwiftUI

/// Full resizable native macOS Main Window modeled after Apple Mail (`NavigationSplitView`).
///
/// Strictly follows Apple HIG:
/// - `sidebars.md`: At most 2 levels, toggleable, no critical controls pinned to the bottom.
/// - `toolbars.md`: Concise view title (never the app name), logical groups, `Label` items,
///   no opaque custom toolbar background, native `.searchable(placement: .toolbar)` trailing search.
/// - `lists-and-tables.md`: Native `List(selection:)` with keyboard selection (`↑`/`↓`), Return to open,
///   swipe actions, and contextual menus.
public struct MainInboxWindowView: View {
    @Bindable var store: AppStore

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        NavigationSplitView {
            sidebar(lang: lang)
                .navigationSplitViewColumnWidth(min: 190, ideal: 220, max: 280)
        } content: {
            contentColumn(lang: lang)
                .navigationSplitViewColumnWidth(min: 300, ideal: 380, max: 520)
        } detail: {
            detailColumn(lang: lang)
        }
        .navigationTitle(currentWindowTitle(lang: lang))
        .searchable(
            text: $store.searchText,
            placement: .toolbar,
            prompt: L10n.t("search.placeholder", language: lang)
        )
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

                    Divider()

                    Button(L10n.t("menu.manage_filters", language: lang)) {
                        store.onOpenSettings?(.filters)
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
                            : "line.3.horizontal.decrease.circle"
                    )
                }
                .help(L10n.t("nav.filters", language: lang))

                Button {
                    Task { await store.markAllRead() }
                } label: {
                    Label(L10n.t("action.mark_all_read", language: lang), systemImage: "checkmark.circle")
                }
                .disabled(store.snapshot.unreadCount == 0)
                .help(L10n.t("action.mark_all_read", language: lang))
            }
        }
        .sheet(
            isPresented: Binding(
                get: { store.presentingAddAccountForge != nil },
                set: { if !$0 { store.cancelDeviceFlow(); store.presentingAddAccountForge = nil } }
            )
        ) {
            AddAccountSheet(
                store: store,
                initialForge: store.presentingAddAccountForge ?? "github"
            )
        }
    }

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

    private func sidebar(lang: AppLanguage) -> some View {
        List(selection: $store.sidebarSelection) {
            Section(L10n.t("sidebar.section.smart", language: lang)) {
                Label(L10n.t("nav.inbox", language: lang), systemImage: "tray")
                    .badge(Int(store.snapshot.totalCount))
                    .tag(SidebarDestination.inbox)

                Label(L10n.t("sidebar.unread", language: lang), systemImage: "circle.badge")
                    .badge(Int(store.snapshot.unreadCount))
                    .tag(SidebarDestination.unread)

                Label(L10n.t("sidebar.review_requests", language: lang), systemImage: "arrow.triangle.pull")
                    .badge(
                        (store.facetCounts.reasons["review_requested"] ?? 0)
                            + (store.facetCounts.reasons["approval_requested"] ?? 0)
                    )
                    .tag(SidebarDestination.reviewRequests)

                Label(L10n.t("sidebar.mentions", language: lang), systemImage: "at")
                    .badge(
                        (store.facetCounts.reasons["mention"] ?? 0)
                            + (store.facetCounts.reasons["team_mention"] ?? 0)
                    )
                    .tag(SidebarDestination.mentions)

                Label(L10n.t("sidebar.assigned", language: lang), systemImage: "person.badge.clock")
                    .badge(store.facetCounts.reasons["assign"] ?? 0)
                    .tag(SidebarDestination.assigned)
            }

            if !store.snapshot.accounts.isEmpty {
                Section(L10n.t("settings.pane.accounts", language: lang)) {
                    ForEach(store.snapshot.accounts, id: \.id) { account in
                        let bucket = store.snapshot.accountNotifications.first(where: { $0.accountId == account.id })
                        Label {
                            VStack(alignment: .leading, spacing: 1) {
                                Text("@\(account.login)")
                                    .lineLimit(1)
                                Text(account.hostname)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                        } icon: {
                            Image(systemName: bucket?.error != nil
                                ? "exclamationmark.triangle.fill"
                                : PresentationMapping.forgeSymbol(account.forge))
                                .foregroundStyle(bucket?.error != nil ? Color.orange : Color.secondary)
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

    @ViewBuilder
    private func contentColumn(lang: AppLanguage) -> some View {
        if store.snapshot.accounts.isEmpty {
            ContentUnavailableView {
                Label(L10n.t("empty.welcome.title", language: lang), systemImage: "bell.badge")
            } description: {
                Text(L10n.t("empty.welcome.subtitle", language: lang))
            } actions: {
                Button(L10n.t("accounts.add_button", language: lang)) {
                    store.presentingAddAccountForge = "github"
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
                                    isCompactPopover: false
                                )
                                .tag(notif.compositeKey)
                            }
                        } header: {
                            HStack {
                                Text(repoName)
                                    .font(.subheadline.weight(.semibold))
                                Spacer()
                                Text("\(repoItems.count)")
                                    .font(.caption.monospacedDigit())
                                    .foregroundStyle(.secondary)
                            }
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
                            isCompactPopover: false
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
