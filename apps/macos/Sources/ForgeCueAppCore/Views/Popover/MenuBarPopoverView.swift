import ForgeCueFFI
import SwiftUI

/// Focused, airy native macOS Menu Bar Popover (`popovers.md › Best practices`).
///
/// Single purpose: rapid 3-second glance and notification triage.
/// - No Electron-style vertical sidebar rail, no nested popovers, no Settings wall crammed inside.
/// - Standard native `NSSearchField`, native `List` with swipe actions & context menus,
///   inline row disclosure for details, and direct triggers to open the full Inbox Window (`⌘1`)
///   or dedicated macOS Settings window (`⌘,`).
public struct MenuBarPopoverView: View {
    @Bindable var store: AppStore

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let items = store.popoverNotifications()

        VStack(spacing: 0) {
            // Top functional header (no opaque color background; respects native NSPopover vibrancy)
            headerBar(lang: lang)

            if !store.snapshot.accounts.isEmpty {
                NativeSearchField(
                    text: $store.searchText,
                    placeholder: L10n.t("search.placeholder", language: lang),
                    focusRequestToken: store.searchFocusRequestToken
                )
                .frame(height: 28)
                .padding(.horizontal, 12)
                .padding(.bottom, 8)
            }

            // Contextual status banners (progressive disclosure — only rendered when needed)
            contextualBanners(lang: lang)

            Divider()

            // Main content area
            contentArea(items: items, lang: lang)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .forgeCueScrollEdgeTop()

            if let message = store.transientStatusMessage {
                Divider()
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                    Text(message)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    Spacer()
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
            }
        }
        .frame(width: 420, height: 540)
    }

    private func headerBar(lang: AppLanguage) -> some View {
        HStack(spacing: 8) {
            Text(L10n.t("nav.inbox", language: lang))
                .font(.headline)

            if store.snapshot.unreadCount > 0 {
                Text("\(store.snapshot.unreadCount)")
                    .font(.caption.weight(.semibold).monospacedDigit())
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .background(Color(nsColor: .quaternaryLabelColor).opacity(0.35), in: Capsule())
                    .accessibilityLabel(L10n.f("menubar.a11y.unread_count", language: lang, Int(store.snapshot.unreadCount)))
            }

            if store.syncProgress.inProgress {
                ProgressView()
                    .controlSize(.small)
                    .accessibilityLabel(L10n.t("status.syncing", language: lang))
            }

            Spacer()

            if !store.snapshot.accounts.isEmpty {
                // Quick Filter & View Menu
                Menu {
                    Toggle(
                        L10n.t("menu.participating_only", language: lang),
                        isOn: Binding(
                            get: { store.config.settings.participating },
                            set: { _ in store.toggleParticipating() }
                        )
                    )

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

                    if store.snapshot.accounts.count > 1 {
                        Section(L10n.t("filters.accounts", language: lang)) {
                            ForEach(store.snapshot.accounts, id: \.id) { acct in
                                Toggle(
                                    "@\(acct.login) (\(acct.hostname))",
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
                        store.onOpenSettings?(.filters)
                    }

                    if store.hasActiveFilters {
                        Button(L10n.t("filters.clear_all", language: lang)) {
                            store.clearAllFilters()
                        }
                    }
                } label: {
                    Image(systemName: store.hasActiveFilters
                        ? "line.3.horizontal.decrease.circle.fill"
                        : "line.3.horizontal.decrease.circle")
                        .foregroundStyle(store.hasActiveFilters ? Color.accentColor : Color.secondary)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .frame(width: 26, height: 26)
                .help(L10n.t("nav.filters", language: lang))
                .accessibilityLabel(L10n.t("nav.filters", language: lang))

                Button {
                    Task { await store.refreshNow(force: true) }
                } label: {
                    Image(systemName: "arrow.clockwise")
                        .frame(width: 24, height: 24)
                }
                .buttonStyle(.borderless)
                .disabled(store.syncProgress.inProgress)
                .help(L10n.t("action.refresh", language: lang))
                .accessibilityLabel(L10n.t("action.refresh", language: lang))
            }

            Button {
                store.onOpenMainWindow?()
            } label: {
                Image(systemName: "macwindow")
                    .frame(width: 24, height: 24)
            }
            .buttonStyle(.borderless)
            .help(L10n.t("action.open_window", language: lang))
            .accessibilityLabel(L10n.t("action.open_window", language: lang))

            Menu {
                if !store.snapshot.accounts.isEmpty {
                    Button {
                        Task { await store.markAllRead() }
                    } label: {
                        Label(L10n.t("action.mark_all_read", language: lang), systemImage: "checkmark.circle")
                    }
                    .disabled(store.snapshot.unreadCount == 0)

                    Button {
                        store.openAccountWebShortcut("notifications")
                    } label: {
                        Label(L10n.t("menu.open_web_notifications", language: lang), systemImage: "safari")
                    }

                    Divider()
                }

                Button {
                    store.onOpenSettings?(.accounts)
                } label: {
                    Label(L10n.t("settings.pane.accounts", language: lang), systemImage: "person.crop.circle")
                }

                Button {
                    store.onOpenSettings?(nil)
                } label: {
                    Label(L10n.t("menu.settings", language: lang), systemImage: "gearshape")
                }

                Divider()

                Button {
                    NSApp.terminate(nil)
                } label: {
                    Label(L10n.t("menu.quit", language: lang), systemImage: "power")
                }
            } label: {
                Image(systemName: "ellipsis.circle")
                    .frame(width: 24, height: 24)
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .help(L10n.t("menu.more", language: lang))
            .accessibilityLabel(L10n.t("menu.more", language: lang))
        }
        .padding(.horizontal, 12)
        .padding(.top, 10)
        .padding(.bottom, 8)
    }

    @ViewBuilder
    private func contextualBanners(lang: AppLanguage) -> some View {
        if store.snapshot.accountNotifications.contains(where: { $0.ssoRequired }) {
            HStack(spacing: 8) {
                Image(systemName: "lock.shield")
                    .foregroundStyle(.orange)
                Text(L10n.t("banner.sso_required", language: lang))
                    .font(.subheadline)
                Spacer()
                Button(L10n.t("settings.pane.accounts", language: lang)) {
                    store.onOpenSettings?(.accounts)
                }
                .buttonStyle(.link)
                .font(.subheadline)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Color.orange.opacity(0.10))
        }

        if let err = store.lastErrorMessage {
            HStack(spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(.orange)
                Text(err)
                    .font(.subheadline)
                    .lineLimit(2)
                Spacer()
                Button {
                    store.lastErrorMessage = nil
                } label: {
                    Image(systemName: "xmark")
                        .font(.caption)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(L10n.t("action.dismiss", language: lang))
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Color.orange.opacity(0.10))
        }
    }

    @ViewBuilder
    private func contentArea(items: [FfiNotification], lang: AppLanguage) -> some View {
        if store.snapshot.accounts.isEmpty {
            ContentUnavailableView {
                Label(L10n.t("empty.welcome.title", language: lang), systemImage: "bell.badge")
            } description: {
                Text(L10n.t("empty.welcome.subtitle", language: lang))
            } actions: {
                Button(L10n.t("accounts.add_button", language: lang)) {
                    store.onOpenSettings?(.accounts)
                    store.presentingAddAccountForge = "github"
                }
                .buttonStyle(.borderedProminent)
            }
        } else if store.snapshot.status == "offline" && items.isEmpty {
            ContentUnavailableView {
                Label(L10n.errorTitle("OFFLINE", language: lang), systemImage: "wifi.slash")
            } description: {
                Text(L10n.errorDescription("OFFLINE", language: lang))
            } actions: {
                Button(L10n.t("action.retry", language: lang)) {
                    Task { await store.refreshNow(force: true) }
                }
            }
        } else if store.snapshot.status == "error", let globalErr = store.snapshot.globalError, items.isEmpty {
            ContentUnavailableView {
                Label(L10n.errorTitle(globalErr.kind, language: lang), systemImage: "exclamationmark.triangle")
            } description: {
                Text(L10n.errorDescription(globalErr.kind, language: lang))
            } actions: {
                if globalErr.kind == "BAD_CREDENTIALS" || globalErr.kind == "MISSING_SCOPES" {
                    Button(L10n.t("settings.pane.accounts", language: lang)) {
                        store.onOpenSettings?(.accounts)
                    }
                    .buttonStyle(.borderedProminent)
                } else {
                    Button(L10n.t("action.retry", language: lang)) {
                        Task { await store.refreshNow(force: true) }
                    }
                }
            }
        } else if store.snapshot.status == "loading" && items.isEmpty {
            VStack(spacing: 10) {
                ProgressView()
                Text(L10n.t("status.syncing", language: lang))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if items.isEmpty {
            if store.hasActiveFilters {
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
            notificationList(items: items, lang: lang)
        }
    }

    private func notificationList(items: [FfiNotification], lang: AppLanguage) -> some View {
        let groupedByAccount = Dictionary(grouping: items, by: \.accountId)
        let showAccountHeader = store.snapshot.accounts.count > 1 || store.config.ui.showAccountHeader

        return List {
            ForEach(store.snapshot.accounts, id: \.id) { account in
                let acctItems = groupedByAccount[account.id] ?? []
                let bucket = store.snapshot.accountNotifications.first(where: { $0.accountId == account.id })

                if !acctItems.isEmpty || bucket?.error != nil {
                    if showAccountHeader {
                        accountHeader(account: account, count: acctItems.count)
                            .listRowInsets(EdgeInsets(top: 6, leading: 12, bottom: 2, trailing: 12))
                            .listRowSeparator(.hidden)
                    }

                    if !store.collapsedAccountIds.contains(account.id) {
                        if let acctErr = bucket?.error {
                            Label(
                                "\(L10n.errorTitle(acctErr.kind, language: lang)): \(L10n.errorDescription(acctErr.kind, language: lang))",
                                systemImage: "exclamationmark.circle.fill"
                            )
                            .font(.subheadline)
                            .foregroundStyle(.red)
                        } else if store.config.ui.groupBy == "REPOSITORY" {
                            let repoOrder = orderedRepoNames(acctItems)
                            let byRepo = Dictionary(grouping: acctItems, by: \.repoFullName)
                            ForEach(repoOrder, id: \.self) { repoName in
                                let repoItems = byRepo[repoName] ?? []
                                let repoKey = "\(account.id):\(repoName)"
                                Section {
                                    if !store.collapsedRepoKeys.contains(repoKey) {
                                        ForEach(repoItems, id: \.compositeKey) { notif in
                                            popoverRow(notif: notif, account: account, showInlineRepo: false)
                                        }
                                    }
                                } header: {
                                    repoSectionHeader(
                                        account: account,
                                        repoName: repoName,
                                        repoItems: repoItems,
                                        repoKey: repoKey,
                                        lang: lang
                                    )
                                }
                            }
                        } else {
                            ForEach(acctItems, id: \.compositeKey) { notif in
                                popoverRow(notif: notif, account: account, showInlineRepo: true)
                            }
                        }
                    }
                }
            }
        }
        .listStyle(.plain)
    }

    private func popoverRow(notif: FfiNotification, account: FfiAccount, showInlineRepo: Bool) -> some View {
        let isExpanded = store.expandedPopoverNotificationKey == notif.compositeKey
        return NotificationRowView(
            store: store,
            notification: notif,
            account: account,
            actionFailure: store.actionFailure(for: notif.compositeKey),
            showInlineRepo: showInlineRepo,
            isCompactPopover: true,
            isExpanded: isExpanded,
            onToggleExpand: {
                store.expandedPopoverNotificationKey = isExpanded ? nil : notif.compositeKey
            }
        )
        .onTapGesture {
            Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
        }
    }

    private func accountHeader(account: FfiAccount, count: Int) -> some View {
        let collapsed = store.collapsedAccountIds.contains(account.id)
        return HStack(spacing: 6) {
            Button {
                if collapsed {
                    store.collapsedAccountIds.remove(account.id)
                } else {
                    store.collapsedAccountIds.insert(account.id)
                }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    Text("@\(account.login)")
                        .font(.subheadline.weight(.semibold))
                    Text("· \(account.hostname)")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain)
            Spacer()
            Text("\(count)")
                .font(.caption.monospacedDigit())
                .foregroundStyle(.secondary)
        }
    }

    private func repoSectionHeader(
        account: FfiAccount,
        repoName: String,
        repoItems: [FfiNotification],
        repoKey: String,
        lang: AppLanguage
    ) -> some View {
        let collapsed = store.collapsedRepoKeys.contains(repoKey)
        let hasUnread = repoItems.contains(where: \.unread)

        return HStack(spacing: 6) {
            Button {
                if collapsed {
                    store.collapsedRepoKeys.remove(repoKey)
                } else {
                    store.collapsedRepoKeys.insert(repoKey)
                }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.caption)
                        .foregroundStyle(.tertiary)
                    Text(repoName)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Text("\(repoItems.count)")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain)

            Spacer()

            if hasUnread {
                if account.capabilities.markAsDone {
                    Button {
                        Task { await store.markRepository(accountId: account.id, repoFullName: repoName, asDone: true) }
                    } label: {
                        Image(systemName: "checkmark.circle")
                            .frame(width: 22, height: 22)
                    }
                    .buttonStyle(.borderless)
                    .help(L10n.t("action.mark_repo_done", language: lang))
                    .accessibilityLabel(L10n.t("action.mark_repo_done", language: lang))
                }
                Button {
                    Task { await store.markRepository(accountId: account.id, repoFullName: repoName, asDone: false) }
                } label: {
                    Image(systemName: "checkmark")
                        .frame(width: 22, height: 22)
                }
                .buttonStyle(.borderless)
                .help(L10n.t("action.mark_repo_read", language: lang))
                .accessibilityLabel(L10n.t("action.mark_repo_read", language: lang))
            }
        }
        .padding(.vertical, 2)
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
