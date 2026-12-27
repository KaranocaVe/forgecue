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
    @FocusState private var isContainerFocused: Bool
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
            contentScrollArea(lang: lang)
                .frame(maxWidth: .infinity, maxHeight: .infinity)

            if let message = store.transientStatusMessage {
                TransientToastPill(message: message)
                    .padding(.bottom, 54)
                    .transition(.opacity)
            }
        }
        .frame(width: 420, height: 580)
        .background(MenuBarShellBackground())
        .focusable()
        .focused($isContainerFocused)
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
            guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return .ignored }
            Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
            return .handled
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
        .onKeyPress(phases: .down) { press in
            handlePopoverCommandShortcut(press)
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
        .focusedSceneValue(\.focusSearchAction) {
            openSearch()
        }
        .onAppear {
            store.isMenuBarPopoverActive = true
            store.handleSurfaceFocused()
            if !store.searchText.isEmpty {
                isSearchExpanded = true
            } else {
                isContainerFocused = true
            }
        }
        .onDisappear {
            store.isMenuBarPopoverActive = false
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
                    isActive: store.activeFilterCount > 0 || store.config.settings.participating,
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
                : (colorScheme == .dark
                    ? Color(red: 0.14, green: 0.15, blue: 0.17, opacity: 0.65)
                    : Color.primary.opacity(0.065)),
            in: Capsule()
        )
        .overlay {
            if isSearchFocused {
                Capsule()
                    .strokeBorder(Color.accentColor.opacity(0.78), lineWidth: 1.5)
            } else if colorScheme == .dark && !reduceTransparency {
                Capsule()
                    .strokeBorder(Color.white.opacity(0.11), lineWidth: 0.5)
            }
        }
    }

    // MARK: - Scrollable Translucent Module Stream

    @ViewBuilder
    private func contentScrollArea(lang: AppLanguage) -> some View {
        let isSearching = !store.searchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let usesGeneralizedGroups = ["ACCOUNT", "SOURCE_CATEGORY", "URGENCY"].contains(store.config.ui.groupBy)
        let failedAccountSections = isSearching ? [] : store.popoverAccountSections.filter { $0.error != nil }
        let displayedAccountSections = isSearching
            ? store.popoverAccountSections.filter { !$0.notifications.isEmpty }
            : store.popoverAccountSections
        let showGlobalErrorInEmpty = (store.snapshot.status == "error" && store.snapshot.globalError != nil)

        VStack(spacing: 0) {
            headerChrome(lang: lang)

            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(colorScheme == .dark ? 0.32 : 0.40))
                .frame(height: 0.5)

            if store.popoverItems.isEmpty {
                VStack(spacing: 0) {
                    if !failedAccountSections.isEmpty && !showGlobalErrorInEmpty {
                        VStack(spacing: 8) {
                            ForEach(failedAccountSections) { failed in
                                if let acctErr = failed.error {
                                    accountErrorCard(account: failed.account, error: acctErr, lang: lang)
                                }
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.top, 10)
                        .padding(.bottom, 6)
                    }

                    InboxEmptyStateView(
                        store: store,
                        language: lang,
                        isFiltered: store.hasActiveFilters,
                        addAccountHost: .settings
                    )
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .padding(.horizontal, 16)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    ScrollViewReader { proxy in
                        LazyVStack(alignment: .leading, spacing: 14) {
                            if store.config.ui.groupBy == "DATE" {
                                ForEach(failedAccountSections) { failed in
                                    if let acctErr = failed.error {
                                        accountErrorCard(account: failed.account, error: acctErr, lang: lang)
                                    }
                                }
                                InsetSurfaceCard(cornerRadius: 16) {
                                    notificationCardBody(
                                        notifications: store.popoverItems,
                                        account: nil,
                                        showInlineRepo: true
                                    )
                                }
                            } else if usesGeneralizedGroups {
                                ForEach(failedAccountSections) { failed in
                                    if let acctErr = failed.error {
                                        accountErrorCard(account: failed.account, error: acctErr, lang: lang)
                                    }
                                }
                                ForEach(store.popoverGroups) { group in
                                    generalizedPopoverGroup(group: group, lang: lang)
                                }
                            } else {
                                let showAccountHeader = store.snapshot.accounts.count > 1 || store.config.ui.showAccountHeader
                                ForEach(displayedAccountSections) { acctSection in
                                    accountSectionView(
                                        acctSection: acctSection,
                                        showAccountHeader: showAccountHeader,
                                        showErrorCard: !isSearching,
                                        lang: lang
                                    )
                                }
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.top, 10)
                        .padding(.bottom, 14)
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
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .forgeCueScrollEdge([.top, .bottom], soft: true)
            }

            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(colorScheme == .dark ? 0.32 : 0.40))
                .frame(height: 0.5)

            capsuleFooter(lang: lang)
        }
    }

    private func accountErrorCard(account: FfiAccount, error: FfiErrorInfo, lang: AppLanguage) -> some View {
        let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
        let isAuthError = error.kind == "BAD_CREDENTIALS" || error.kind == "MISSING_SCOPES"

        return VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(
                        colorScheme == .light
                            ? Color.orange.mix(with: .black, by: 0.14)
                            : Color.orange.mix(with: .white, by: 0.16)
                    )
                    .padding(.top, 1)

                VStack(alignment: .leading, spacing: 2) {
                    Text("\(PresentationMapping.displayAccountHandle(account)) · \(L10n.errorTitle(error.kind, language: lang))")
                        .font(.callout.weight(.semibold))
                        .foregroundStyle(.primary)
                        .fixedSize(horizontal: false, vertical: true)
                    Text(L10n.errorDescription(error.kind, language: lang))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            HStack {
                Spacer(minLength: 4)
                if isAuthError {
                    AppleCapsuleActionButton(prominent: false, compact: true) {
                        store.presentAddAccountSheet(
                            forge: account.forge,
                            hostname: account.hostname,
                            host: .settings
                        )
                    } label: {
                        Text(L10n.t("accounts.reauthenticate", language: lang))
                            .fixedSize()
                    }
                } else {
                    AppleCapsuleActionButton(prominent: false, compact: true) {
                        Task { await store.refreshNow(force: true) }
                    } label: {
                        Text(L10n.t("action.retry", language: lang))
                            .fixedSize()
                    }
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .background(Color.orange.opacity(colorScheme == .dark ? 0.18 : 0.11), in: shape)
        .overlay(
            shape.strokeBorder(
                Color.orange.opacity(colorScheme == .dark ? 0.36 : 0.28),
                lineWidth: 0.5
            )
        )
    }

    private func generalizedGroupTitle(_ group: RepoNotificationSection, lang: AppLanguage) -> String {
        switch group.groupBy {
        case "URGENCY":
            return L10n.urgencyLabel(group.repoFullName, language: lang)
        case "SOURCE_CATEGORY":
            if let cat = group.sourceCategory {
                return L10n.sourceCategoryTitle(cat, language: lang)
            }
            return PresentationMapping.displayContainerName(group.repoFullName)
        case "ACCOUNT":
            if let aid = group.accountId, let acct = store.account(for: aid) {
                return PresentationMapping.displayAccountHandle(acct)
            }
            return PresentationMapping.displayContainerName(group.repoFullName)
        default:
            return PresentationMapping.displayContainerName(group.repoFullName)
        }
    }

    private func generalizedPopoverGroup(group: RepoNotificationSection, lang: AppLanguage) -> some View {
        let collapsed = store.collapsedRepoKeys.contains(group.id)
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 5) {
                Button {
                    toggleCollapse(&store.collapsedRepoKeys, id: group.id)
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                            .font(.system(size: 10, weight: .semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 11)
                        Text(generalizedGroupTitle(group, lang: lang))
                            .font(.callout.weight(.semibold))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                        if let subtitle = group.subtitle, !subtitle.isEmpty {
                            Text("· \(subtitle)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                        Text("\(group.notifications.count)")
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                Spacer(minLength: 6)
            }
            .padding(.horizontal, 4)

            if !collapsed {
                InsetSurfaceCard(cornerRadius: 16) {
                    notificationCardBody(
                        notifications: group.notifications,
                        account: group.accountId.flatMap { store.account(for: $0) },
                        showInlineRepo: true
                    )
                }
            }
        }
    }

    @ViewBuilder
    private func accountSectionView(
        acctSection: AccountPopoverSection,
        showAccountHeader: Bool,
        showErrorCard: Bool,
        lang: AppLanguage
    ) -> some View {
        let account = acctSection.account

        VStack(alignment: .leading, spacing: 8) {
            if showAccountHeader {
                accountEyebrow(account: account, count: acctSection.notifications.count)
            }

            if !store.collapsedAccountIds.contains(account.id) {
                if showErrorCard, let acctErr = acctSection.error {
                    accountErrorCard(account: account, error: acctErr, lang: lang)
                }
                if store.config.ui.groupBy != "DATE" && !acctSection.repoSections.isEmpty {
                    ForEach(acctSection.repoSections) { repoSection in
                        let redundantHeader = showAccountHeader && (
                            repoSection.repoFullName == account.login
                                || PresentationMapping.displayContainerName(repoSection.repoFullName)
                                == PresentationMapping.displayAccountHandle(account)
                        )
                        if redundantHeader {
                            InsetSurfaceCard(cornerRadius: 16) {
                                notificationCardBody(
                                    notifications: repoSection.notifications,
                                    account: account,
                                    showInlineRepo: false
                                )
                            }
                        } else {
                            repositoryCardGroup(
                                account: account,
                                repoSection: repoSection,
                                lang: lang
                            )
                        }
                    }
                } else if !acctSection.notifications.isEmpty {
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
                    Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(PresentationMapping.forgeTint(account.forge))
                    Text(PresentationMapping.displayAccountHandle(account))
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .layoutPriority(1)
                    Text("· \(PresentationMapping.displayHost(account.hostname, forge: account.forge))")
                        .font(.system(size: 11.5))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if collapsed {
                        Image(systemName: "chevron.right")
                            .font(.system(size: 9.5, weight: .semibold))
                            .foregroundStyle(.secondary)
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Spacer(minLength: 4)

            Text("\(count)")
                .font(.system(size: 11, weight: .medium).monospacedDigit())
                .foregroundStyle(.secondary)
                .fixedSize()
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
        let allowSafeBulkDone = account.capabilities.markAsDone && !PresentationMapping.isDestructiveDone(account)
        let bulkDoneKey = account.capabilities.doneSemantics == "local_dismiss"
            ? "action.mark_group_dismiss"
            : "action.mark_group_done"
        let bulkDoneSymbol = L10n.doneActionSymbol(doneSemantics: account.capabilities.doneSemantics)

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

                        Text(PresentationMapping.displayContainerName(repoSection.repoFullName))
                            .font(.callout.weight(.semibold))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .truncationMode(.middle)

                        Text("\(repoSection.notifications.count)")
                            .font(.callout.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .fixedSize()
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Spacer(minLength: 6)

                if hasUnread {
                    HStack(spacing: 2) {
                        if allowSafeBulkDone {
                            CompactHoverIconButton(
                                systemImage: bulkDoneSymbol,
                                helpText: L10n.t(bulkDoneKey, language: lang),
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
                            helpText: L10n.t("action.mark_group_read", language: lang),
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
                    if allowSafeBulkDone {
                        Button {
                            Task {
                                await store.markRepository(
                                    accountId: account.id,
                                    repoFullName: repoSection.repoFullName,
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
                                accountId: account.id,
                                repoFullName: repoSection.repoFullName,
                                asDone: false
                            )
                        }
                    } label: {
                        Label(L10n.t("action.mark_group_read", language: lang), systemImage: "envelope.open")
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
        account: FfiAccount?,
        showInlineRepo: Bool
    ) -> some View {
        VStack(spacing: 0) {
            ForEach(Array(notifications.enumerated()), id: \.element.compositeKey) { idx, notif in
                let key = notif.compositeKey
                MenuBarNotificationCardRow(
                    store: store,
                    notification: notif,
                    account: account ?? store.account(for: notif.accountId),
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
        let status = footerStatus(lang: lang)

        return HStack(spacing: 6) {
            AppleCapsuleActionButton(prominent: false, isDisabled: !canRefresh) {
                Task { await store.refreshNow(force: true) }
            } label: {
                HStack(spacing: 6) {
                    Circle()
                        .fill(status.color)
                        .frame(width: 7, height: 7)
                    Text(status.text)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }
            .layoutPriority(0)
            .help(L10n.t("action.refresh", language: lang))

            Spacer(minLength: 4)

            if store.snapshot.unreadCount > 0 {
                AppleCapsuleActionButton(prominent: false) {
                    Task { await store.markAllRead() }
                } label: {
                    Text(L10n.t("action.mark_all_read", language: lang))
                        .lineLimit(1)
                }
                .fixedSize()
                .layoutPriority(1)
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

                if store.updater.isConfigured {
                    Button {
                        store.updater.checkForUpdates()
                    } label: {
                        Label(L10n.t("menu.check_for_updates", language: lang), systemImage: "arrow.down.circle")
                    }
                    .disabled(!store.updater.canCheckForUpdates)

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

    /// Single unified footer status state machine guaranteeing dot color and label never disagree.
    private func footerStatus(lang: AppLanguage) -> (color: Color, text: String) {
        if !store.snapshot.isOnline || store.snapshot.status == "offline" {
            return (.secondary, L10n.t("status.offline", language: lang))
        }
        if store.syncProgress.inProgress {
            return (.orange, L10n.t("status.syncing", language: lang))
        }
        if store.snapshot.status == "error" || store.lastErrorMessage != nil {
            return (.red, L10n.t("status.error_short", language: lang))
        }
        if store.snapshot.failedAccountCount > 0 {
            return (
                .orange,
                L10n.plural("status.partial_failure", count: Int(store.snapshot.failedAccountCount), language: lang)
            )
        }
        let count = store.snapshot.accounts.count
        if count == 0 {
            return (.secondary, L10n.t("status.no_accounts", language: lang))
        }
        if count == 1, let acct = store.snapshot.accounts.first {
            return (.green, PresentationMapping.displayAccountHandle(acct))
        }
        return (.green, L10n.plural("status.accounts_count", count: count, language: lang))
    }

    // MARK: - Search & Keyboard Navigation Helpers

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
        isContainerFocused = true
    }

    private func toggleExpanded(_ key: String) {
        store.expandedPopoverNotificationKey = (store.expandedPopoverNotificationKey == key) ? nil : key
    }

    private func handlePopoverCommandShortcut(_ press: KeyPress) -> KeyPress.Result {
        guard press.modifiers.contains(.command) else { return .ignored }

        // Match `press.key` (unmodified key equivalent) rather than `press.characters` so
        // macOS Option-composed shortcuts (`⌥⌘X`, `⇧⌥⌘R`) resolve reliably instead of `≈`/`‰`.
        let key = String(press.key.character).lowercased()
        let hasShift = press.modifiers.contains(.shift)
        let hasOption = press.modifiers.contains(.option)

        if key == "f" && !hasShift && !hasOption && !store.snapshot.accounts.isEmpty {
            openSearch()
            return .handled
        }
        if key == "," && !hasShift && !hasOption {
            store.openSettings(pane: nil)
            return .handled
        }
        if key == "1" && !hasShift && !hasOption {
            store.onOpenMainWindow?()
            return .handled
        }
        if key == "n" && hasShift && !hasOption && !isSearchFocused {
            store.presentAddAccountSheet(forge: "github", host: .settings)
            return .handled
        }
        if key == "p" && hasShift && !hasOption && !isSearchFocused {
            guard !store.snapshot.accounts.isEmpty, !store.snapshot.configStatus.readOnly else { return .ignored }
            store.toggleParticipating()
            return .handled
        }
        if key == "x" && hasOption && !isSearchFocused {
            guard store.hasActiveFilters else { return .ignored }
            store.clearAllFilters()
            return .handled
        }
        if key == "r" && !hasShift && !hasOption {
            guard !store.snapshot.accounts.isEmpty, !store.syncProgress.inProgress else { return .ignored }
            Task { await store.refreshNow(force: true) }
            return .handled
        }
        if key == "m" && hasShift && !hasOption && !isSearchFocused {
            guard store.snapshot.unreadCount > 0 else { return .ignored }
            Task { await store.markAllRead() }
            return .handled
        }

        guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return .ignored }
        let account = store.account(for: notif.accountId)

        if key == "d" && !hasShift && !hasOption {
            guard PresentationMapping.canMarkAsDone(notif, account: account) else { return .ignored }
            store.requestMarkAsDone(accountId: notif.accountId, ids: [notif.id], title: notif.title)
            return .handled
        }
        if key == "r" && hasShift && hasOption {
            guard account?.capabilities.remoteResolve == true else { return .ignored }
            Task { await store.resolveNotifications(accountId: notif.accountId, ids: [notif.id]) }
            return .handled
        }
        if key == "r" && hasShift && !hasOption {
            guard notif.unread else { return .ignored }
            Task { await store.markAsRead(accountId: notif.accountId, ids: [notif.id]) }
            return .handled
        }
        if key == "u" && hasShift && !hasOption {
            guard account?.capabilities.unsubscribeThread == true else { return .ignored }
            Task { await store.unsubscribe(accountId: notif.accountId, notificationId: notif.id) }
            return .handled
        }
        if key == "c" && hasShift && !hasOption {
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
