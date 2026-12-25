import AppKit
import ForgeCueFFI
import SwiftUI

/// Native macOS 26/27 Menu Bar popover (`MenuBarExtra(..., style: .window)`).
///
/// Modeled directly on Apple's macOS Tahoe/27 Calendar Info Popover, Control Center, and Mail:
/// - Pure native `MenuBarExtra(.window)` Liquid Glass container with concentric geometry
///   (`16pt` borderless translucent modules, `12pt` row highlights, `Capsule` controls).
/// - Apple Mail-style semantic Category Capsule bar (`All`, `Unread`, `Reviews`) replacing
///   legacy rectangular `NSSegmentedControl` chrome.
/// - Calendar / Notification Center capsule footer row (`[● @account]  [Mark All Read] (⚙) (•••)`)
///   with native `.scrollEdgeEffectStyle(.soft)` transition — zero hard edge-to-edge `Divider()`.
/// - Complete keyboard navigation (`↑`/`↓`, `Return`, `Space`, `⌘F`, `⌘R`, `⌘D`, `⇧⌘R`, `Esc`).
public struct MenuBarInboxView: View {
    @Bindable var store: AppStore

    @State private var isSearchExpanded: Bool = false
    @State private var hoveredRepoKey: String?
    @FocusState private var isSearchFocused: Bool

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        ZStack(alignment: .bottom) {
            VStack(spacing: 0) {
                headerChrome(lang: lang)

                contentScrollArea(lang: lang)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)

                capsuleFooter(lang: lang)
            }

            if let message = store.transientStatusMessage {
                TransientToastPill(message: message)
                    .padding(.bottom, 54)
                    .transition(.opacity)
            }
        }
        .frame(width: 420, height: 580)
        .background(MenuBarShellBackground())
        .focusable()
        .focusEffectDisabled()
        .onKeyPress(.downArrow) {
            movePopoverSelection(delta: 1)
            return .handled
        }
        .onKeyPress(.upArrow) {
            movePopoverSelection(delta: -1)
            return .handled
        }
        .onKeyPress(.return) {
            if let notif = selectedPopoverNotification {
                Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
                return .handled
            }
            return .ignored
        }
        .onKeyPress(.space) {
            guard !isSearchFocused, let key = store.popoverSelectedKey else { return .ignored }
            toggleExpanded(key)
            return .handled
        }
        .onKeyPress(.escape) {
            if isSearchExpanded {
                closeSearch()
                return .handled
            }
            if store.expandedPopoverNotificationKey != nil {
                store.expandedPopoverNotificationKey = nil
                return .handled
            }
            return .ignored
        }
        .onKeyPress(characters: CharacterSet(charactersIn: "dDrRuUcCfFmM,1")) { press in
            handlePopoverCommandShortcut(press)
        }
        .focusedSceneValue(\.focusSearchAction) {
            openSearch()
        }
        .onAppear {
            store.handleSurfaceFocused()
            if !store.searchText.isEmpty {
                isSearchExpanded = true
            }
        }
        .onChange(of: store.searchFocusRequestToken) { _, _ in
            openSearch()
        }
    }

    // MARK: - Top Header + Apple Mail Category Capsules

    private func headerChrome(lang: AppLanguage) -> some View {
        VStack(spacing: 11) {
            HStack(spacing: 8) {
                Text(L10n.t("nav.inbox", language: lang))
                    .font(.system(size: 17, weight: .bold))
                    .foregroundStyle(.primary)

                if store.syncProgress.inProgress {
                    ProgressView()
                        .controlSize(.small)
                        .scaleEffect(0.8)
                        .accessibilityLabel(L10n.t("status.syncing", language: lang))
                }

                Spacer(minLength: 8)

                headerActionCluster(lang: lang)
            }
            .padding(.horizontal, 14)
            .padding(.top, 14)

            if !store.snapshot.accounts.isEmpty {
                MailCategoryCapsuleBar(
                    options: PopoverScope.allCases,
                    selection: $store.popoverScope,
                    symbol: { $0.symbolName },
                    title: { $0.title(language: lang) },
                    count: { scope in
                        switch scope {
                        case .all: return Int(store.snapshot.totalCount)
                        case .unread: return Int(store.snapshot.unreadCount)
                        case .reviews: return store.reviewRequestsCount
                        }
                    }
                )
                .padding(.horizontal, 14)

                if isSearchExpanded {
                    inlineSearchField(lang: lang)
                        .padding(.horizontal, 14)
                        .transition(.opacity)
                }
            }

            if store.needsSsoBanner || store.lastErrorMessage != nil {
                InboxBannerStack(store: store, language: lang, compact: true)
                    .padding(.horizontal, 14)
            }
        }
        .padding(.bottom, 10)
    }

    private func headerActionCluster(lang: AppLanguage) -> some View {
        HStack(spacing: 6) {
            if !store.snapshot.accounts.isEmpty {
                PopoverCircleActionButton(
                    systemImage: "magnifyingglass",
                    isActive: isSearchExpanded || !store.searchText.isEmpty,
                    helpText: L10n.t("action.search", language: lang)
                ) {
                    if isSearchExpanded {
                        closeSearch()
                    } else {
                        openSearch()
                    }
                }

                PopoverCircleMenuButton(
                    systemImage: "line.3.horizontal.decrease",
                    isActive: store.hasActiveFilters,
                    helpText: L10n.t("nav.filters", language: lang)
                ) {
                    InboxFilterMenuContent(store: store, language: lang)
                }

                PopoverCircleActionButton(
                    systemImage: "arrow.clockwise",
                    isDisabled: store.syncProgress.inProgress,
                    helpText: L10n.t("action.refresh", language: lang)
                ) {
                    Task { await store.refreshNow(force: true) }
                }
            }

            PopoverCircleActionButton(
                systemImage: "macwindow",
                helpText: L10n.t("action.open_window", language: lang)
            ) {
                store.onOpenMainWindow?()
            }
        }
    }

    private func inlineSearchField(lang: AppLanguage) -> some View {
        HStack(spacing: 7) {
            Image(systemName: "magnifyingglass")
                .font(.callout.weight(.medium))
                .foregroundStyle(.secondary)

            TextField(
                L10n.t("search.placeholder", language: lang),
                text: $store.searchText
            )
            .textFieldStyle(.plain)
            .font(.body)
            .focused($isSearchFocused)

            Button {
                closeSearch()
            } label: {
                Image(systemName: "xmark.circle.fill")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .frame(width: 24, height: 24)
                    .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(L10n.t("action.dismiss", language: lang))
        }
        .padding(.leading, 11)
        .padding(.trailing, 5)
        .frame(height: 30)
        .background(
            reduceTransparency
                ? Color(nsColor: .textBackgroundColor)
                : Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.065),
            in: Capsule()
        )
        .overlay {
            if isSearchFocused {
                Capsule()
                    .strokeBorder(Color.accentColor.opacity(0.75), lineWidth: 1.5)
            }
        }
    }

    // MARK: - Scrollable Translucent Module Stream

    @ViewBuilder
    private func contentScrollArea(lang: AppLanguage) -> some View {
        if store.popoverAccountSections.isEmpty {
            InboxEmptyStateView(
                store: store,
                language: lang,
                isFiltered: store.hasActiveFilters || store.popoverScope != .all,
                addAccountHost: .settings
            )
            .padding(.horizontal, 16)
        } else {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 14) {
                        let showAccountHeader = store.snapshot.accounts.count > 1 || store.config.ui.showAccountHeader

                        ForEach(store.popoverAccountSections) { acctSection in
                            accountSectionView(
                                acctSection: acctSection,
                                showAccountHeader: showAccountHeader,
                                lang: lang
                            )
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.top, 2)
                    .padding(.bottom, 10)
                }
                .forgeCueScrollEdge([.top, .bottom], soft: true)
                .onChange(of: store.popoverSelectedKey) { _, newKey in
                    guard let newKey else { return }
                    if reduceMotion {
                        proxy.scrollTo(newKey, anchor: .center)
                    } else {
                        withAnimation(.easeOut(duration: 0.12)) {
                            proxy.scrollTo(newKey, anchor: .center)
                        }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func accountSectionView(
        acctSection: AccountPopoverSection,
        showAccountHeader: Bool,
        lang: AppLanguage
    ) -> some View {
        let account = acctSection.account

        VStack(alignment: .leading, spacing: 8) {
            if showAccountHeader {
                accountEyebrow(account: account, count: acctSection.notifications.count)
            }

            if !store.collapsedAccountIds.contains(account.id) {
                if let acctErr = acctSection.error {
                    InsetSurfaceCard(cornerRadius: 16) {
                        HStack(spacing: 8) {
                            Image(systemName: "exclamationmark.triangle.fill")
                                .foregroundStyle(.red)
                            Text("\(L10n.errorTitle(acctErr.kind, language: lang)): \(L10n.errorDescription(acctErr.kind, language: lang))")
                                .font(.callout)
                                .foregroundStyle(.primary)
                            Spacer(minLength: 0)
                        }
                        .padding(14)
                    }
                } else if store.config.ui.groupBy != "DATE" && !acctSection.repoSections.isEmpty {
                    ForEach(acctSection.repoSections) { repoSection in
                        repositoryCardGroup(
                            account: account,
                            repoSection: repoSection,
                            lang: lang
                        )
                    }
                } else {
                    InsetSurfaceCard(cornerRadius: 16) {
                        notificationCardBody(
                            notifications: acctSection.notifications,
                            account: account,
                            showInlineRepo: true
                        )
                    }
                }
            }
        }
    }

    private func accountEyebrow(account: FfiAccount, count: Int) -> some View {
        let collapsed = store.collapsedAccountIds.contains(account.id)
        return HStack(spacing: 6) {
            Button {
                toggleCollapse(&store.collapsedAccountIds, id: account.id)
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(.tertiary)
                    Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.secondary)
                    Text("@\(account.login)")
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.primary)
                    Text("· \(PresentationMapping.displayHost(account.hostname))")
                        .font(.system(size: 11.5))
                        .foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain)

            Spacer()

            Text("\(count)")
                .font(.system(size: 11, weight: .medium).monospacedDigit())
                .foregroundStyle(.tertiary)
        }
        .padding(.horizontal, 4)
    }

    private func repositoryCardGroup(
        account: FfiAccount,
        repoSection: RepoNotificationSection,
        lang: AppLanguage
    ) -> some View {
        let collapsed = store.collapsedRepoKeys.contains(repoSection.id)
        let hasUnread = repoSection.notifications.contains(where: \.unread)
        let isRepoHovered = hoveredRepoKey == repoSection.id

        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 5) {
                Button {
                    toggleCollapse(&store.collapsedRepoKeys, id: repoSection.id)
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 11)

                        Text(repoSection.repoFullName)
                            .font(.callout.weight(.semibold))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .truncationMode(.middle)

                        Text("\(repoSection.notifications.count)")
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(.tertiary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Spacer(minLength: 6)

                if hasUnread {
                    HStack(spacing: 2) {
                        if account.capabilities.markAsDone {
                            CompactHoverIconButton(
                                systemImage: "checkmark",
                                helpText: L10n.t("action.mark_repo_done", language: lang),
                                symbolSize: 11.5,
                                symbolWeight: .semibold
                            ) {
                                Task {
                                    await store.markRepository(
                                        accountId: account.id,
                                        repoFullName: repoSection.repoFullName,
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
                                    accountId: account.id,
                                    repoFullName: repoSection.repoFullName,
                                    asDone: false
                                )
                            }
                        }
                    }
                    .opacity(isRepoHovered ? 1.0 : 0.0)
                }
            }
            .padding(.horizontal, 4)
            .onHover { hovering in
                hoveredRepoKey = hovering ? repoSection.id : (hoveredRepoKey == repoSection.id ? nil : hoveredRepoKey)
            }
            .contextMenu {
                if hasUnread {
                    if account.capabilities.markAsDone {
                        Button {
                            Task {
                                await store.markRepository(
                                    accountId: account.id,
                                    repoFullName: repoSection.repoFullName,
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
                                accountId: account.id,
                                repoFullName: repoSection.repoFullName,
                                asDone: false
                            )
                        }
                    } label: {
                        Label(L10n.t("action.mark_repo_read", language: lang), systemImage: "envelope.open")
                    }
                }
            }

            if !collapsed {
                InsetSurfaceCard(cornerRadius: 16) {
                    notificationCardBody(
                        notifications: repoSection.notifications,
                        account: account,
                        showInlineRepo: false
                    )
                }
            }
        }
    }

    private func notificationCardBody(
        notifications: [FfiNotification],
        account: FfiAccount,
        showInlineRepo: Bool
    ) -> some View {
        VStack(spacing: 0) {
            ForEach(Array(notifications.enumerated()), id: \.element.compositeKey) { idx, notif in
                let key = notif.compositeKey
                MenuBarNotificationCardRow(
                    store: store,
                    notification: notif,
                    account: account,
                    actionFailure: store.actionFailure(for: key),
                    showInlineRepo: showInlineRepo,
                    isSelected: store.popoverSelectedKey == key,
                    isExpanded: store.expandedPopoverNotificationKey == key,
                    onToggleExpand: { toggleExpanded(key) },
                    onOpen: {
                        Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
                    }
                )
                .id(key)

                if idx < notifications.count - 1 {
                    Rectangle()
                        .fill(Color(nsColor: .separatorColor).opacity(0.45))
                        .frame(height: 0.5)
                        // Pixel-exact leading alignment beneath Title text:
                        // 4pt row pad + 10pt inner leading + 6pt dot + 5pt gap + 28pt badge + 10pt gap = 63pt
                        .padding(.leading, 63)
                        .padding(.trailing, 14)
                }
            }
        }
        .padding(.vertical, 4)
    }

    // MARK: - Calendar / Notification Center Capsule Footer Row (Zero Hard Divider)

    private func capsuleFooter(lang: AppLanguage) -> some View {
        let canRefresh = !store.snapshot.accounts.isEmpty && !store.syncProgress.inProgress

        return HStack(spacing: 6) {
            AppleCapsuleActionButton(prominent: false, isDisabled: !canRefresh) {
                Task { await store.refreshNow(force: true) }
            } label: {
                HStack(spacing: 6) {
                    Circle()
                        .fill(footerStatusColor)
                        .frame(width: 7, height: 7)
                    Text(footerStatusText(lang: lang))
                        .lineLimit(1)
                }
            }
            .help(L10n.t("action.refresh", language: lang))

            Spacer(minLength: 4)

            if store.snapshot.unreadCount > 0 {
                AppleCapsuleActionButton(prominent: false) {
                    Task { await store.markAllRead() }
                } label: {
                    Text(L10n.t("action.mark_all_read", language: lang))
                        .lineLimit(1)
                }
            }

            PopoverCircleActionButton(
                systemImage: "gearshape",
                helpText: L10n.t("menu.settings", language: lang)
            ) {
                store.openSettings(pane: nil)
            }

            PopoverCircleMenuButton(
                systemImage: "ellipsis",
                helpText: L10n.t("menu.more", language: lang)
            ) {
                if !store.snapshot.accounts.isEmpty {
                    Button {
                        store.openAccountWebShortcut("notifications")
                    } label: {
                        Label(L10n.t("menu.open_web_notifications", language: lang), systemImage: "globe")
                    }

                    Button {
                        store.openSettings(pane: .accounts)
                    } label: {
                        Label(L10n.t("settings.pane.accounts", language: lang), systemImage: "person.crop.circle")
                    }

                    Divider()
                } else {
                    Button {
                        store.presentAddAccountSheet(forge: "github", host: .settings)
                    } label: {
                        Label(L10n.t("accounts.add_button", language: lang), systemImage: "person.badge.plus")
                    }
                    Divider()
                }

                Button(L10n.t("menu.quit", language: lang)) {
                    NSApp.terminate(nil)
                }
            }
        }
        .padding(.horizontal, 14)
        .padding(.top, 10)
        .padding(.bottom, 14)
    }

    private var footerStatusColor: Color {
        if !store.snapshot.isOnline || store.snapshot.status == "offline" {
            return .secondary
        }
        if store.snapshot.status == "error" || store.lastErrorMessage != nil {
            return .red
        }
        if store.snapshot.failedAccountCount > 0 {
            return .orange
        }
        if store.syncProgress.inProgress {
            return .orange
        }
        return .green
    }

    private func footerStatusText(lang: AppLanguage) -> String {
        if !store.snapshot.isOnline || store.snapshot.status == "offline" {
            return L10n.t("status.offline", language: lang)
        }
        if store.syncProgress.inProgress {
            return L10n.t("status.syncing", language: lang)
        }
        if store.snapshot.status == "error" {
            return L10n.t("status.error_short", language: lang)
        }
        if store.snapshot.failedAccountCount > 0 {
            return L10n.f("status.partial_failure", language: lang, Int(store.snapshot.failedAccountCount))
        }
        let count = store.snapshot.accounts.count
        if count == 0 {
            return L10n.t("status.up_to_date", language: lang)
        }
        if count == 1, let acct = store.snapshot.accounts.first {
            return "@\(acct.login)"
        }
        return L10n.f("status.accounts_count", language: lang, count)
    }

    // MARK: - Search & Keyboard Navigation Helpers

    private var selectedPopoverNotification: FfiNotification? {
        guard let key = store.popoverSelectedKey else { return nil }
        return store.popoverItems.first(where: { $0.compositeKey == key })
    }

    private func openSearch() {
        if reduceMotion {
            isSearchExpanded = true
        } else {
            withAnimation(.easeOut(duration: 0.14)) {
                isSearchExpanded = true
            }
        }
        isSearchFocused = true
    }

    private func closeSearch() {
        store.searchText = ""
        isSearchFocused = false
        if reduceMotion {
            isSearchExpanded = false
        } else {
            withAnimation(.easeOut(duration: 0.12)) {
                isSearchExpanded = false
            }
        }
    }

    private func toggleExpanded(_ key: String) {
        store.expandedPopoverNotificationKey = (store.expandedPopoverNotificationKey == key) ? nil : key
    }

    private func handlePopoverCommandShortcut(_ press: KeyPress) -> KeyPress.Result {
        guard press.modifiers.contains(.command) else { return .ignored }

        let key = press.characters.lowercased()
        let hasShift = press.modifiers.contains(.shift)

        if key == "f" && !hasShift && !store.snapshot.accounts.isEmpty {
            openSearch()
            return .handled
        }
        if key == "," && !hasShift {
            store.openSettings(pane: nil)
            return .handled
        }
        if key == "1" && !hasShift {
            store.onOpenMainWindow?()
            return .handled
        }
        if key == "r" && !hasShift {
            guard !store.snapshot.accounts.isEmpty, !store.syncProgress.inProgress else { return .ignored }
            Task { await store.refreshNow(force: true) }
            return .handled
        }
        if key == "m" && hasShift && !isSearchFocused {
            guard store.snapshot.unreadCount > 0 else { return .ignored }
            Task { await store.markAllRead() }
            return .handled
        }

        guard !isSearchFocused, let notif = selectedPopoverNotification else { return .ignored }
        let account = store.account(for: notif.accountId)

        if key == "d" && !hasShift {
            guard notif.unread, account?.capabilities.markAsDone == true else { return .ignored }
            Task { await store.markAsDone(accountId: notif.accountId, ids: [notif.id]) }
            return .handled
        }
        if key == "r" && hasShift {
            guard notif.unread else { return .ignored }
            Task { await store.markAsRead(accountId: notif.accountId, ids: [notif.id]) }
            return .handled
        }
        if key == "u" && hasShift {
            guard account?.capabilities.unsubscribeThread == true else { return .ignored }
            Task { await store.unsubscribe(accountId: notif.accountId, notificationId: notif.id) }
            return .handled
        }
        if key == "c" && hasShift {
            Task { await store.copyShareableLink(accountId: notif.accountId, notificationId: notif.id) }
            return .handled
        }

        return .ignored
    }

    private func movePopoverSelection(delta: Int) {
        let items = store.popoverItems
        guard !items.isEmpty else { return }
        if let current = store.popoverSelectedKey,
           let idx = items.firstIndex(where: { $0.compositeKey == current })
        {
            let next = max(0, min(items.count - 1, idx + delta))
            store.popoverSelectedKey = items[next].compositeKey
        } else {
            store.popoverSelectedKey = delta > 0 ? items.first?.compositeKey : items.last?.compositeKey
        }
    }

    private func toggleCollapse(_ set: inout Set<String>, id: String) {
        if set.contains(id) {
            set.remove(id)
        } else {
            set.insert(id)
        }
    }
}
