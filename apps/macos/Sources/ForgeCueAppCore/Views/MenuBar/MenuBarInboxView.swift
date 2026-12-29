import AppKit
import ForgeCueFFI
import SwiftUI

/// Native macOS 26/27 Menu Bar popover (`MenuBarExtra(..., style: .window)`).
///
/// Dynamic HIG invariants:
/// - Dismisses cleanly before opening Main Window, Settings, or Sparkle (`popovers.md › Best practices`).
/// - Adaptive popover height (`340–580pt`), floating `safeAreaInset` header/footer with authentic
///   `.scrollEdgeEffectStyle(.automatic)` and zero decorative divider seams (`scroll-views.md`).
/// - Conflict-free keyboard navigation strictly over visible (uncollapsed) items (`↑`/`↓`, `Return`,
///   `Space`, `⌫`, `⌘C`, `⌘F`, `⌘R`, `⌘D`, `⇧⌘R`, `Esc`), never hijacking `⌃⌘D`/`⌃⌘F`.
/// - Zero glass-on-glass toasts, non-destructive Search Clear (`×`), and undoable triage.
public struct MenuBarInboxView: View {
    @Bindable var store: AppStore

    @State private var isSearchExpanded: Bool = false
    @State private var hoveredRepoKey: String?
    @State private var touchRevealedRepoKey: String?
    @FocusState private var isContainerFocused: Bool
    @FocusState private var isSearchFocused: Bool

    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState
    @Environment(\.undoManager) private var undoManager

    public init(store: AppStore) {
        self.store = store
    }

    private var adaptiveHeight: CGFloat {
        let count = store.visiblePopoverItems.count
        let hasErrorCards = store.popoverAccountSections.contains(where: { $0.error != nil })
        if store.snapshot.accounts.isEmpty || (count == 0 && !hasErrorCards) {
            return 340
        }
        if count <= 2 && !hasErrorCards {
            return 410
        }
        if count == 3 && !hasErrorCards {
            return 490
        }
        return 580
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        ZStack(alignment: .bottom) {
            contentScrollArea(lang: lang)
                .frame(maxWidth: .infinity, maxHeight: .infinity)

            if let toast = store.transientToast {
                TransientToastPill(
                    toast: toast,
                    language: lang,
                    onGlassSurface: true,
                    onUndo: { id in store.undoPendingCommit(id: id) },
                    onDismiss: { store.dismissTransientStatus() }
                )
                .padding(.bottom, 56)
            }
        }
        .frame(width: 420, height: adaptiveHeight)
        .background(MenuBarShellBackground())
        .focusable()
        .focused($isContainerFocused)
        .focusEffectDisabled()
        .onKeyPress(.downArrow) {
            if isSearchFocused {
                isSearchFocused = false
                isContainerFocused = true
            }
            movePopoverSelection(delta: 1)
            return .handled
        }
        .onKeyPress(.upArrow) {
            if isSearchFocused {
                isSearchFocused = false
                isContainerFocused = true
            }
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
        .onKeyPress(.delete) {
            guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return .ignored }
            let account = store.account(for: notif.accountId)
            guard PresentationMapping.canMarkAsDone(notif, account: account) else { return .ignored }
            store.requestMarkAsDone(
                accountId: notif.accountId,
                ids: [notif.id],
                title: notif.title,
                host: .menuBarPopover,
                undoManager: undoManager
            )
            return .handled
        }
        .onKeyPress(.escape) {
            if isSearchExpanded {
                if !store.popoverSearchText.isEmpty {
                    store.clearPopoverSearchOnly()
                    return .handled
                }
                closeSearch()
                return .handled
            }
            if store.expandedPopoverNotificationKey != nil {
                store.expandedPopoverNotificationKey = nil
                return .handled
            }
            dismissPopover()
            return .handled
        }
        .onKeyPress(phases: .down) { press in
            handlePopoverCommandShortcut(press)
        }
        .modifier(HostScopedConfirmationModifier(store: store, host: .menuBarPopover))
        .focusedSceneValue(\.focusSearchAction) {
            openSearch()
        }
        .focusedSceneValue(\.inboxCommandContext, buildPopoverCommandContext(lang: lang))
        .onChange(of: controlActiveState) { _, state in
            if state != .key {
                hoveredRepoKey = nil
                touchRevealedRepoKey = nil
            }
        }
        .onAppear {
            store.isMenuBarPopoverActive = true
            store.handleSurfaceFocused()
            if !store.popoverSearchText.isEmpty {
                isSearchExpanded = true
            } else {
                isContainerFocused = true
            }
        }
        .onDisappear {
            store.isMenuBarPopoverActive = false
            hoveredRepoKey = nil
            touchRevealedRepoKey = nil
        }
    }

    private func dismissPopover() {
        store.isMenuBarPopoverActive = false
        dismiss()
        store.onDismissMenuBarPopover?()
    }

    private func buildPopoverCommandContext(lang: AppLanguage) -> InboxCommandContext {
        let selected = store.selectedPopoverNotification
        let account = selected.flatMap { store.account(for: $0.accountId) }
        let canDone = selected.map { PresentationMapping.canMarkAsDone($0, account: account) } ?? false
        let doneLabel = L10n.doneActionLabel(doneSemantics: account?.capabilities.doneSemantics, language: lang)
        let doneSymbol = L10n.doneActionSymbol(doneSemantics: account?.capabilities.doneSemantics)

        let repoUnread = selected.map { item in
            store.visiblePopoverItems.contains {
                $0.accountId == item.accountId && $0.repoFullName == item.repoFullName && $0.unread
            }
        } ?? false
        let repoAllowSafeDone = repoUnread
            && account?.capabilities.markAsDone == true
            && !PresentationMapping.isDestructiveDone(account)

        return InboxCommandContext(
            host: .menuBarPopover,
            selectedCount: selected == nil ? 0 : 1,
            canOpen: selected != nil,
            canCopy: selected != nil,
            canMarkRead: selected?.unread == true,
            canMarkDone: canDone,
            doneLabel: doneLabel,
            doneSymbol: doneSymbol,
            canUnsubscribe: selected != nil && account?.capabilities.unsubscribeThread == true,
            canResolve: selected != nil && account?.capabilities.remoteResolve == true,
            canMarkRepoRead: repoUnread,
            canMarkRepoDone: repoAllowSafeDone,
            selectedRepoLabel: selected.map { PresentationMapping.displayContainerName($0.repoFullName) },
            canSelectAll: false,
            openSelected: {
                guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return }
                Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
            },
            copySelected: {
                guard let notif = store.selectedPopoverNotification else { return }
                Task { await store.copyShareableLink(accountId: notif.accountId, notificationId: notif.id) }
            },
            markSelectedRead: {
                guard !isSearchFocused, let notif = store.selectedPopoverNotification, notif.unread else { return }
                Task { await store.markAsRead(accountId: notif.accountId, ids: [notif.id]) }
            },
            markSelectedDone: {
                guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return }
                store.requestMarkAsDone(
                    accountId: notif.accountId,
                    ids: [notif.id],
                    title: notif.title,
                    host: .menuBarPopover,
                    undoManager: undoManager
                )
            },
            unsubscribeSelected: {
                guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return }
                store.requestUnsubscribeNotifications([notif], undoManager: undoManager)
            },
            resolveSelected: {
                guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return }
                store.requestResolveNotifications([notif], undoManager: undoManager)
            },
            markRepoRead: {
                guard let notif = store.selectedPopoverNotification else { return }
                store.requestMarkRepository(
                    accountId: notif.accountId,
                    repoFullName: notif.repoFullName,
                    asDone: false,
                    undoManager: undoManager
                )
            },
            markRepoDone: {
                guard let notif = store.selectedPopoverNotification else { return }
                store.requestMarkRepository(
                    accountId: notif.accountId,
                    repoFullName: notif.repoFullName,
                    asDone: true,
                    undoManager: undoManager
                )
            },
            selectAll: {},
            requestMarkAllRead: {
                store.requestMarkAllRead(host: .menuBarPopover)
            },
            focusSearch: {
                openSearch()
            }
        )
    }

    // MARK: - Top Header + Apple Mail Category Capsules

    private func headerChrome(lang: AppLanguage) -> some View {
        VStack(spacing: 10) {
            HStack(spacing: 8) {
                Text(L10n.t("nav.inbox", language: lang))
                    .font(.title3.weight(.bold))
                    .foregroundStyle(.primary)
                    .accessibilityAddTraits(.isHeader)

                if store.syncProgress.inProgress {
                    ForgeCueSyncProgressIndicator(progress: store.syncProgress, language: lang)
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
                    isActive: isSearchExpanded || store.hasActivePopoverSearch,
                    helpText: L10n.t("tooltip.search_popover", language: lang),
                    accessibilityLabel: L10n.t("action.search", language: lang),
                    accessibilityValue: isSearchExpanded ? L10n.t("a11y.expanded", language: lang) : ""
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
                    helpText: L10n.t("tooltip.filters", language: lang),
                    accessibilityLabel: L10n.t("nav.filters", language: lang),
                    accessibilityValue: store.activeFilterCount > 0
                        ? L10n.plural("filters.active_summary", count: store.activeFilterCount, language: lang)
                        : ""
                ) {
                    InboxFilterMenuContent(store: store, language: lang, host: .menuBarPopover)
                }

                PopoverCircleActionButton(
                    systemImage: "arrow.clockwise",
                    isDisabled: store.syncProgress.inProgress,
                    helpText: L10n.t("tooltip.refresh", language: lang),
                    accessibilityLabel: L10n.t("action.refresh", language: lang)
                ) {
                    Task { await store.refreshNow(force: true) }
                }
            }

            PopoverCircleActionButton(
                systemImage: "macwindow",
                helpText: L10n.t("tooltip.open_inbox_window", language: lang),
                accessibilityLabel: L10n.t("action.open_window", language: lang)
            ) {
                dismissPopover()
                store.onOpenMainWindow?()
            }
        }
    }

    private func inlineSearchField(lang: AppLanguage) -> some View {
        let scopedPrompt = store.popoverScope == .all
            ? L10n.t("search.placeholder", language: lang)
            : L10n.f("search.placeholder_scoped", language: lang, store.popoverScope.title(language: lang))

        return HStack(spacing: 7) {
            Image(systemName: "magnifyingglass")
                .font(.callout.weight(.medium))
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)

            TextField(scopedPrompt, text: $store.popoverSearchText)
                .textFieldStyle(.plain)
                .font(.body)
                .focused($isSearchFocused)
                .onSubmit {
                    isSearchFocused = false
                    isContainerFocused = true
                    if let first = store.visiblePopoverItems.first {
                        store.popoverSelectedKey = first.compositeKey
                    }
                }

            if !store.popoverSearchText.isEmpty {
                Button {
                    store.clearPopoverSearchOnly()
                    isSearchFocused = true
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .frame(width: 24, height: 24)
                        .contentShape(Circle())
                }
                .buttonStyle(TactilePressButtonStyle())
                .help(L10n.t("tooltip.clear_search", language: lang))
                .accessibilityLabel(L10n.t("action.clear_search", language: lang))
            }
        }
        .padding(.leading, 11)
        .padding(.trailing, 5)
        .padding(.vertical, 4)
        .frame(minHeight: 30)
        .background(
            reduceTransparency
                ? Color(nsColor: .textBackgroundColor)
                : (colorScheme == .dark
                    ? Color(nsColor: .controlBackgroundColor).opacity(0.72)
                    : Color.primary.opacity(0.065)),
            in: Capsule()
        )
        .overlay {
            if isSearchFocused {
                Capsule()
                    .strokeBorder(Color.accentColor.opacity(0.82), lineWidth: 1.5)
            } else if contrast == .increased {
                Capsule()
                    .strokeBorder(Color.primary.opacity(0.42), lineWidth: 1)
            } else if colorScheme == .dark && !reduceTransparency {
                Capsule()
                    .strokeBorder(Color.white.opacity(0.11), lineWidth: 0.5)
            }
        }
        .onAppear {
            // Focus after mount so SwiftUI never drops focus on the render pass that toggles `isSearchExpanded`.
            DispatchQueue.main.async {
                isSearchFocused = true
            }
        }
    }

    // MARK: - Scrollable Translucent Module Stream (Floating `safeAreaInset` Header & Footer)

    @ViewBuilder
    private func contentScrollArea(lang: AppLanguage) -> some View {
        let isSearching = store.hasActivePopoverSearch
        let usesGeneralizedGroups = ["ACCOUNT", "SOURCE_CATEGORY", "URGENCY"].contains(store.config.ui.groupBy)
        let failedAccountSections = isSearching ? [] : store.popoverAccountSections.filter { $0.error != nil }
        let displayedAccountSections = isSearching
            ? store.popoverAccountSections.filter { !$0.notifications.isEmpty }
            : store.popoverAccountSections
        let showGlobalErrorInEmpty = (store.snapshot.status == "error" && store.snapshot.globalError != nil)

        Group {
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
                        searchQuery: store.popoverSearchText,
                        isFiltered: store.activeFilterCount > 0,
                        addAccountHost: .settings,
                        confirmationHost: .menuBarPopover,
                        emptyDestinationTitle: store.popoverScope == .all ? nil : store.popoverScope.title(language: lang),
                        onClearSearch: {
                            store.clearPopoverSearchOnly()
                            if isSearchExpanded { isSearchFocused = true }
                        }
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
                        .padding(.top, 8)
                        .padding(.bottom, 12)
                        .onChange(of: store.popoverSelectedKey) { _, newKey in
                            guard let newKey else { return }
                            // Scroll minimally without animated center-lurch on frequent arrow-key taps (`motion.md`, `scroll-views.md`).
                            proxy.scrollTo(newKey)
                        }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .forgeCueScrollEdge([.top, .bottom], soft: false)
            }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            headerChrome(lang: lang)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            capsuleFooter(lang: lang)
        }
    }

    private func accountErrorCard(account: FfiAccount, error: FfiErrorInfo, lang: AppLanguage) -> some View {
        let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
        let isAuthError = error.kind == "BAD_CREDENTIALS" || error.kind == "MISSING_SCOPES"

        return VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top, spacing: 8) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.callout.weight(.semibold))
                    .foregroundStyle(
                        colorScheme == .light
                            ? Color.orange.mix(with: .black, by: 0.14)
                            : Color.orange.mix(with: .white, by: 0.16)
                    )
                    .padding(.top, 1)
                    .accessibilityHidden(true)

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
                        dismissPopover()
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
                Color.orange.opacity(contrast == .increased ? 0.65 : (colorScheme == .dark ? 0.36 : 0.28)),
                lineWidth: contrast == .increased ? 1 : 0.5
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
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 11)
                            .accessibilityHidden(true)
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
                    .frame(minHeight: 24)
                    .contentShape(Rectangle())
                }
                .buttonStyle(TactilePressButtonStyle())
                .accessibilityAddTraits(.isHeader)
                .accessibilityValue(L10n.t(collapsed ? "a11y.collapsed" : "a11y.expanded", language: lang))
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
                accountEyebrow(account: account, count: acctSection.notifications.count, lang: lang)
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

    private func accountEyebrow(account: FfiAccount, count: Int, lang: AppLanguage) -> some View {
        let collapsed = store.collapsedAccountIds.contains(account.id)
        return HStack(spacing: 6) {
            Button {
                toggleCollapse(&store.collapsedAccountIds, id: account.id)
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 10)
                        .accessibilityHidden(true)
                    Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(PresentationMapping.forgeTint(account.forge))
                        .accessibilityHidden(true)
                    Text(PresentationMapping.displayAccountHandle(account))
                        .font(.callout.weight(.semibold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .layoutPriority(1)
                    Text("· \(PresentationMapping.displayHost(account.hostname, forge: account.forge))")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                .frame(minHeight: 24)
                .contentShape(Rectangle())
            }
            .buttonStyle(TactilePressButtonStyle())
            .accessibilityAddTraits(.isHeader)
            .accessibilityValue(L10n.t(collapsed ? "a11y.collapsed" : "a11y.expanded", language: lang))

            Spacer(minLength: 4)

            Text("\(count)")
                .font(.caption.weight(.medium).monospacedDigit())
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
        let isRevealed = (hoveredRepoKey == repoSection.id) || (touchRevealedRepoKey == repoSection.id)
        let allowSafeBulkDone = account.capabilities.markAsDone && !PresentationMapping.isDestructiveDone(account)
        let bulkDoneKey = account.capabilities.doneSemantics == "local_dismiss"
            ? "action.mark_group_dismiss"
            : "action.mark_group_done"
        let bulkDoneSymbol = L10n.doneActionSymbol(doneSemantics: account.capabilities.doneSemantics)
        let repoInFlight = store.inFlightRepoKeys.contains("\(account.id):\(repoSection.repoFullName)")

        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 5) {
                Button {
                    toggleCollapse(&store.collapsedRepoKeys, id: repoSection.id)
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 11)
                            .accessibilityHidden(true)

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
                    .frame(minHeight: 24)
                    .contentShape(Rectangle())
                }
                .buttonStyle(TactilePressButtonStyle())
                .accessibilityAddTraits(.isHeader)
                .accessibilityValue(L10n.t(collapsed ? "a11y.collapsed" : "a11y.expanded", language: lang))

                Spacer(minLength: 6)

                if hasUnread {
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
                                    accountId: account.id,
                                    repoFullName: repoSection.repoFullName,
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
                                accountId: account.id,
                                repoFullName: repoSection.repoFullName,
                                asDone: false,
                                undoManager: undoManager
                            )
                        }
                    }
                    .opacity(isRevealed ? 1.0 : 0.0)
                    .allowsHitTesting(isRevealed)
                    .accessibilityHidden(!isRevealed)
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
                            store.requestMarkRepository(
                                accountId: account.id,
                                repoFullName: repoSection.repoFullName,
                                asDone: true,
                                undoManager: undoManager
                            )
                        } label: {
                            Label(L10n.t(bulkDoneKey, language: lang), systemImage: bulkDoneSymbol)
                        }
                    }
                    Button {
                        store.requestMarkRepository(
                            accountId: account.id,
                            repoFullName: repoSection.repoFullName,
                            asDone: false,
                            undoManager: undoManager
                        )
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
                    isListFocused: isContainerFocused && !isSearchFocused,
                    isExpanded: store.expandedPopoverNotificationKey == key,
                    onSelect: {
                        store.popoverSelectedKey = key
                    },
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
                        .accessibilityHidden(true)
                    Text(status.text)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }
            .layoutPriority(0)
            .help(status.tooltip)
            .accessibilityHint(L10n.t("tooltip.refresh", language: lang))

            Spacer(minLength: 4)

            if store.snapshot.unreadCount > 0 {
                AppleCapsuleActionButton(prominent: false, isDisabled: store.isMarkingAllRead) {
                    store.requestMarkAllRead(host: .menuBarPopover)
                } label: {
                    Text(L10n.t("action.mark_all_read_ellipsis", language: lang))
                        .lineLimit(1)
                }
                .fixedSize()
                .layoutPriority(1)
                .help(L10n.t("tooltip.mark_all_read", language: lang))
            }

            PopoverCircleActionButton(
                systemImage: "gearshape",
                helpText: L10n.t("tooltip.open_settings", language: lang),
                accessibilityLabel: L10n.t("menu.settings", language: lang)
            ) {
                dismissPopover()
                store.openSettings(pane: nil)
            }

            PopoverCircleMenuButton(
                systemImage: "ellipsis",
                helpText: L10n.t("tooltip.more_actions", language: lang),
                accessibilityLabel: L10n.t("menu.more", language: lang)
            ) {
                if !store.snapshot.accounts.isEmpty {
                    Button {
                        dismissPopover()
                        store.openAccountWebShortcut("notifications")
                    } label: {
                        Label(L10n.t("menu.open_web_notifications", language: lang), systemImage: "globe")
                    }

                    Button {
                        dismissPopover()
                        store.openSettings(pane: .accounts)
                    } label: {
                        Label(L10n.t("settings.pane.accounts", language: lang), systemImage: "person.crop.circle")
                    }

                    Divider()
                } else {
                    Button {
                        dismissPopover()
                        store.presentAddAccountSheet(forge: "github", host: .settings)
                    } label: {
                        Label(L10n.t("accounts.add_button", language: lang), systemImage: "person.badge.plus")
                    }
                    Divider()
                }

                if store.updater.isConfigured {
                    Button {
                        dismissPopover()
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

    /// Single unified footer status state machine with context-sensitive tooltips (`offering-help.md`).
    private func footerStatus(lang: AppLanguage) -> (color: Color, text: String, tooltip: String) {
        if !store.snapshot.isOnline || store.snapshot.status == "offline" {
            return (.secondary, L10n.t("status.offline", language: lang), L10n.t("tooltip.footer_offline", language: lang))
        }
        if store.syncProgress.inProgress {
            return (.orange, L10n.t("status.syncing", language: lang), L10n.t("tooltip.footer_syncing", language: lang))
        }
        if store.snapshot.status == "error" || store.lastErrorMessage != nil {
            return (.red, L10n.t("status.error_short", language: lang), L10n.t("tooltip.refresh", language: lang))
        }
        if store.snapshot.failedAccountCount > 0 {
            return (
                .orange,
                L10n.plural("status.partial_failure", count: Int(store.snapshot.failedAccountCount), language: lang),
                L10n.t("tooltip.refresh", language: lang)
            )
        }
        let count = store.snapshot.accounts.count
        if count == 0 {
            return (.secondary, L10n.t("status.no_accounts", language: lang), L10n.t("tooltip.add_account", language: lang))
        }
        if count == 1, let acct = store.snapshot.accounts.first {
            return (.green, PresentationMapping.displayAccountHandle(acct), L10n.t("tooltip.refresh", language: lang))
        }
        return (.green, L10n.plural("status.accounts_count", count: count, language: lang), L10n.t("tooltip.refresh", language: lang))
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
    }

    private func closeSearch() {
        // Clear filter synchronously without animating bulk list re-insertion (`motion.md`).
        var noAnim = Transaction()
        noAnim.disablesAnimations = true
        withTransaction(noAnim) {
            store.clearPopoverSearchOnly()
        }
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
        // Always sync keyboard selection to the inspected row so subsequent shortcuts target the visible card.
        store.popoverSelectedKey = key
        store.expandedPopoverNotificationKey = (store.expandedPopoverNotificationKey == key) ? nil : key
    }

    private func handlePopoverCommandShortcut(_ press: KeyPress) -> KeyPress.Result {
        guard press.modifiers.contains(.command) else { return .ignored }
        // Never hijack macOS Control+Command chords (`⌃⌘D` Dictionary Look Up, `⌃⌘F` Full Screen).
        guard !press.modifiers.contains(.control) else { return .ignored }

        let key = String(press.key.character).lowercased()
        let hasShift = press.modifiers.contains(.shift)
        let hasOption = press.modifiers.contains(.option)

        if key == "f" && !hasShift && !store.snapshot.accounts.isEmpty {
            openSearch()
            return .handled
        }
        if key == "," && !hasShift && !hasOption {
            dismissPopover()
            store.openSettings(pane: nil)
            return .handled
        }
        if key == "0" && !hasShift && !hasOption {
            dismissPopover()
            store.onOpenMainWindow?()
            return .handled
        }
        if key == "n" && hasShift && !hasOption && !isSearchFocused {
            dismissPopover()
            store.presentAddAccountSheet(forge: "github", host: .settings)
            return .handled
        }
        if key == "p" && hasOption && !hasShift && !isSearchFocused {
            guard !store.snapshot.accounts.isEmpty, !store.snapshot.configStatus.readOnly else { return .ignored }
            store.toggleParticipating(undoManager: undoManager)
            return .handled
        }
        if key == "x" && hasOption && !isSearchFocused {
            guard store.hasActivePopoverFilters else { return .ignored }
            store.requestClearAllFilters(host: .menuBarPopover, undoManager: undoManager)
            return .handled
        }
        if key == "r" && !hasShift && !hasOption {
            guard !store.snapshot.accounts.isEmpty, !store.syncProgress.inProgress else { return .ignored }
            Task { await store.refreshNow(force: true) }
            return .handled
        }
        if key == "m" && hasShift && !hasOption && !isSearchFocused {
            guard store.snapshot.unreadCount > 0, !store.isMarkingAllRead else { return .ignored }
            store.requestMarkAllRead(host: .menuBarPopover)
            return .handled
        }

        guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return .ignored }
        let account = store.account(for: notif.accountId)

        if key == "d" && !hasShift && !hasOption {
            guard PresentationMapping.canMarkAsDone(notif, account: account) else { return .ignored }
            store.requestMarkAsDone(
                accountId: notif.accountId,
                ids: [notif.id],
                title: notif.title,
                host: .menuBarPopover,
                undoManager: undoManager
            )
            return .handled
        }
        if key == "r" && hasShift && hasOption {
            guard account?.capabilities.remoteResolve == true else { return .ignored }
            store.requestResolveNotifications([notif], undoManager: undoManager)
            return .handled
        }
        if key == "r" && hasShift && !hasOption {
            guard notif.unread else { return .ignored }
            Task { await store.markAsRead(accountId: notif.accountId, ids: [notif.id]) }
            return .handled
        }
        if key == "u" && hasShift && !hasOption {
            guard account?.capabilities.unsubscribeThread == true else { return .ignored }
            store.requestUnsubscribeNotifications([notif], undoManager: undoManager)
            return .handled
        }
        if key == "c" && !hasShift {
            // Supports both standard `⌘C` (when not editing search text) and `⌥⌘C` (`Copy Link`).
            Task { await store.copyShareableLink(accountId: notif.accountId, notificationId: notif.id) }
            return .handled
        }

        return .ignored
    }

    private func movePopoverSelection(delta: Int) {
        let items = store.visiblePopoverItems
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
