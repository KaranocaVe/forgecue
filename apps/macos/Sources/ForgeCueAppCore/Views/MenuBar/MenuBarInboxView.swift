import AppKit
import ForgeCueFFI
import SwiftUI

/// Genuine macOS 26/27 Liquid Glass Menu Bar Window (`MenuBarExtra(..., style: .window)`).
///
/// Modeled directly on Apple's macOS 27 floating panels (`35_spotlight`, `43_control-center`,
/// `14_share-popover`, `popovers.md`):
/// - NEVER paints an opaque `windowBackgroundColor` over the Liquid Glass surface (respects
///   `accessibilityReduceTransparency` automatically when opaque fallback is needed).
/// - Floating header with unified `GlassEffectContainer` circular `.buttonStyle(.glass)` controls
///   on macOS 26+ (Filter button adopts vivid accent fill when active, matching `05_mail_search`).
/// - Pure SwiftUI capsule search bar + native segmented scope picker (`All` · `Unread` · `Reviews`).
/// - Scrollable transparent-background Mail-style notification list with inline expandable triage tray
///   (zero nested popovers, zero vertical icon rail, zero bottom critical bar).
public struct MenuBarInboxView: View {
    @Bindable var store: AppStore
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @FocusState private var isSearchFocused: Bool

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let items = store.popoverNotifications()

        VStack(spacing: 0) {
            // Floating Header Controls
            headerBar(lang: lang)

            // Search + Quick Scope Controls (when signed in)
            if !store.snapshot.accounts.isEmpty {
                VStack(spacing: 8) {
                    capsuleSearchBar(lang: lang)

                    Picker(
                        "",
                        selection: $store.popoverScope
                    ) {
                        ForEach(PopoverScope.allCases) { scope in
                            Text(scope.title(language: lang)).tag(scope)
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(maxWidth: .infinity)
                }
                .padding(.horizontal, 14)
                .padding(.bottom, 10)
            }

            // Contextual Apple Mail Capsule Banners (progressive disclosure)
            if store.needsSsoBanner {
                ContextualCapsuleBanner(
                    symbolName: "lock.shield.fill",
                    tint: .orange,
                    message: L10n.t("banner.sso_required", language: lang),
                    actionTitle: L10n.t("settings.pane.accounts", language: lang),
                    onAction: { store.openSettings(pane: .accounts) },
                    onDismiss: { store.dismissedSsoBanner = true }
                )
                .padding(.horizontal, 14)
                .padding(.bottom, 8)
            }

            if let err = store.lastErrorMessage {
                ContextualCapsuleBanner(
                    symbolName: "exclamationmark.triangle.fill",
                    tint: .red,
                    message: err,
                    onDismiss: { store.lastErrorMessage = nil }
                )
                .padding(.horizontal, 14)
                .padding(.bottom, 8)
            }

            Divider()
                .opacity(0.6)

            // Scrollable Notification Content Layer (zero glass on content rows!)
            contentArea(items: items, lang: lang)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .forgeCueScrollEdgeTop()

            if let message = store.transientStatusMessage {
                Divider()
                    .opacity(0.6)
                HStack(spacing: 6) {
                    Image(systemName: "checkmark.circle.fill")
                        .foregroundStyle(.green)
                    Text(message)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    Spacer()
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 7)
            }
        }
        .frame(width: 400, height: 540)
        .background(reduceTransparency ? Color(nsColor: .windowBackgroundColor) : Color.clear)
        .onAppear {
            store.handleSurfaceFocused()
        }
        .onChange(of: store.searchFocusRequestToken) { _, _ in
            isSearchFocused = true
        }
    }

    // MARK: - Floating Liquid Glass Header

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
                    .background(
                        Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.08),
                        in: Capsule()
                    )
                    .accessibilityLabel(
                        L10n.f("menubar.a11y.unread_count", language: lang, Int(store.snapshot.unreadCount))
                    )
            }

            if store.syncProgress.inProgress {
                ProgressView()
                    .controlSize(.small)
                    .accessibilityLabel(L10n.t("status.syncing", language: lang))
            }

            Spacer()

            HStack(spacing: 4) {
                if !store.snapshot.accounts.isEmpty {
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
                        Image(systemName: store.hasActiveFilters
                            ? "line.3.horizontal.decrease.circle.fill"
                            : "line.3.horizontal.decrease")
                            .font(.system(size: 13.5, weight: .medium))
                            .foregroundStyle(store.hasActiveFilters ? Color.accentColor : Color.secondary)
                            .frame(width: 28, height: 28)
                            .contentShape(Rectangle())
                    }
                    .menuStyle(.borderlessButton)
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .help(L10n.t("nav.filters", language: lang))
                    .accessibilityLabel(L10n.t("nav.filters", language: lang))

                    Button {
                        Task { await store.refreshNow(force: true) }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 13.5, weight: .medium))
                            .foregroundStyle(.secondary)
                            .frame(width: 28, height: 28)
                            .contentShape(Rectangle())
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
                        .font(.system(size: 13.5, weight: .medium))
                        .foregroundStyle(.secondary)
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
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
                        store.openSettings(pane: .accounts)
                    } label: {
                        Label(L10n.t("settings.pane.accounts", language: lang), systemImage: "person.crop.circle")
                    }

                    Button {
                        store.openSettings(pane: nil)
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
                    Image(systemName: "ellipsis")
                        .font(.system(size: 13.5, weight: .medium))
                        .foregroundStyle(.secondary)
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .help(L10n.t("menu.more", language: lang))
                .accessibilityLabel(L10n.t("menu.more", language: lang))
            }
        }
        .padding(.horizontal, 14)
        .padding(.top, 12)
        .padding(.bottom, 10)
    }

    // MARK: - Native Pure SwiftUI Capsule Search Bar

    private func capsuleSearchBar(lang: AppLanguage) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12.5, weight: .medium))
                .foregroundStyle(.secondary)

            TextField(
                L10n.t("search.placeholder", language: lang),
                text: $store.searchText
            )
            .textFieldStyle(.plain)
            .font(.callout)
            .focused($isSearchFocused)

            if !store.searchText.isEmpty {
                Button {
                    store.searchText = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 13))
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(L10n.t("action.dismiss", language: lang))
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(
            Color.primary.opacity(colorScheme == .dark ? 0.09 : 0.06),
            in: Capsule()
        )
        .overlay(
            Capsule()
                .strokeBorder(
                    isSearchFocused ? Color.accentColor.opacity(0.7) : Color.primary.opacity(0.08),
                    lineWidth: isSearchFocused ? 1.5 : 0.5
                )
        )
    }

    // MARK: - Content States & List

    @ViewBuilder
    private func contentArea(items: [FfiNotification], lang: AppLanguage) -> some View {
        if store.snapshot.accounts.isEmpty {
            ContentUnavailableView {
                Label(L10n.t("empty.welcome.title", language: lang), systemImage: "bell.badge")
            } description: {
                Text(L10n.t("empty.welcome.subtitle", language: lang))
            } actions: {
                Button(L10n.t("accounts.add_button", language: lang)) {
                    store.openSettings(pane: .accounts)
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
                        store.openSettings(pane: .accounts)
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
            if store.hasActiveFilters || store.popoverScope != .all {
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
                            .listRowInsets(EdgeInsets(top: 8, leading: 14, bottom: 2, trailing: 14))
                            .listRowSeparator(.hidden)
                            .listRowBackground(Color.clear)
                    }

                    if !store.collapsedAccountIds.contains(account.id) {
                        if let acctErr = bucket?.error {
                            Label(
                                "\(L10n.errorTitle(acctErr.kind, language: lang)): \(L10n.errorDescription(acctErr.kind, language: lang))",
                                systemImage: "exclamationmark.circle.fill"
                            )
                            .font(.subheadline)
                            .foregroundStyle(.red)
                            .listRowBackground(Color.clear)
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
        .scrollContentBackground(.hidden)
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
            isSelected: false,
            isExpanded: isExpanded,
            onToggleExpand: {
                store.expandedPopoverNotificationKey = isExpanded ? nil : notif.compositeKey
            }
        )
        .listRowInsets(EdgeInsets(top: 2, leading: 14, bottom: 2, trailing: 12))
        .listRowBackground(Color.clear)
        .onTapGesture {
            Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
        }
    }

    private func accountHeader(account: FfiAccount, count: Int) -> some View {
        let collapsed = store.collapsedAccountIds.contains(account.id)
        return HStack(spacing: 6) {
            Button {
                toggleCollapse(&store.collapsedAccountIds, id: account.id)
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                    Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    Text("@\(account.login)")
                        .font(.subheadline.weight(.semibold))
                    Text("· \(PresentationMapping.displayHost(account.hostname))")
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
                toggleCollapse(&store.collapsedRepoKeys, id: repoKey)
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.tertiary)
                    Text(repoName)
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    Text("\(repoItems.count)")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(.tertiary)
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

    private func toggleCollapse(_ set: inout Set<String>, id: String) {
        if reduceMotion {
            if set.contains(id) {
                set.remove(id)
            } else {
                set.insert(id)
            }
        } else {
            withAnimation(.snappy(duration: 0.18)) {
                if set.contains(id) {
                    set.remove(id)
                } else {
                    set.insert(id)
                }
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
