import AppKit
import ForgeCueFFI
import SwiftUI

/// Redesigned macOS 26/27 Menu Bar Floating Triage Desk (`MenuBarExtra(..., style: .window)`).
///
/// Built on the two-layer Liquid Glass model (`liquid-glass.md`):
/// - Floating top bar (compact header + full-width quiet lifted scope switcher + on-demand search)
///   and floating bottom utility footer anchored via `.safeAreaInset`.
/// - Luminous inset rounded cards per repository group with genuine scroll-under fade
///   (`.scrollEdgeEffectStyle(.automatic)`), zero muddying over dark backdrops, and full keyboard
///   navigation (`↑`/`↓`, `Return`, `Space`, `⌘F`, `Esc`).
public struct MenuBarInboxView: View {
    @Bindable var store: AppStore

    @State private var isSearchExpanded: Bool = false
    @State private var hoveredRepoKey: String?
    @State private var isMarkAllHovered: Bool = false
    @State private var isFooterStatusHovered: Bool = false
    @FocusState private var isSearchFocused: Bool

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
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
                .safeAreaInset(edge: .top, spacing: 0) {
                    floatingTopChrome(lang: lang)
                }
                .safeAreaInset(edge: .bottom, spacing: 0) {
                    floatingFooterBar(lang: lang)
                }

            if let message = store.transientStatusMessage {
                TransientToastPill(message: message)
                    .padding(.bottom, 54)
                    .transition(.opacity)
            }
        }
        .frame(width: 420, height: 560)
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

    // MARK: - Floating Liquid Glass Top Chrome (Zero Hard Horizontal Wall)

    private func floatingTopChrome(lang: AppLanguage) -> some View {
        VStack(spacing: 9) {
            headerRow(lang: lang)

            if !store.snapshot.accounts.isEmpty {
                QuietSegmentedControl(
                    options: PopoverScope.allCases,
                    selection: $store.popoverScope,
                    title: { $0.title(language: lang) },
                    badge: { scope in
                        switch scope {
                        case .all: return nil
                        case .unread: return store.snapshot.unreadCount > 0 ? Int(store.snapshot.unreadCount) : nil
                        case .reviews: return store.reviewRequestsCount > 0 ? store.reviewRequestsCount : nil
                        }
                    }
                )
                .padding(.horizontal, 12)

                if isSearchExpanded {
                    inlineSearchField(lang: lang)
                        .padding(.horizontal, 12)
                        .transition(.opacity)
                }
            }

            if store.needsSsoBanner || store.lastErrorMessage != nil {
                InboxBannerStack(store: store, language: lang, compact: true)
                    .padding(.horizontal, 12)
            }
        }
        .padding(.bottom, 8)
        .background(edgeFeatherScrim(topToBottom: true))
    }

    /// Delicate borderless vertical feather scrim behind floating Liquid Glass controls
    /// so scrolled card text gently softens as it passes behind floating pills without any hard wall.
    private func edgeFeatherScrim(topToBottom: Bool) -> some View {
        let baseColor: Color = {
            if reduceTransparency {
                return Color(nsColor: .windowBackgroundColor)
            }
            return colorScheme == .light
                ? Color(white: 0.96)
                : Color(red: 0.11, green: 0.11, blue: 0.12)
        }()
        return LinearGradient(
            stops: topToBottom
                ? [
                    .init(color: baseColor.opacity(reduceTransparency ? 1.0 : 0.84), location: 0.0),
                    .init(color: baseColor.opacity(reduceTransparency ? 1.0 : 0.62), location: 0.72),
                    .init(color: baseColor.opacity(0.0), location: 1.0),
                ]
                : [
                    .init(color: baseColor.opacity(0.0), location: 0.0),
                    .init(color: baseColor.opacity(reduceTransparency ? 1.0 : 0.68), location: 0.34),
                    .init(color: baseColor.opacity(reduceTransparency ? 1.0 : 0.88), location: 1.0),
                ],
            startPoint: .top,
            endPoint: .bottom
        )
        .allowsHitTesting(false)
    }

    private func headerRow(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)

        return HStack(spacing: 8) {
            Text(L10n.t("nav.inbox", language: lang))
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(.primary)

            if store.snapshot.unreadCount > 0 {
                Text("\(store.snapshot.unreadCount)")
                    .font(.system(size: 11, weight: .semibold).monospacedDigit())
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 2)
                    .forgeCueGlassCapsule(
                        interactive: false,
                        reduceTransparency: reduceTransparency,
                        increasedContrast: increased,
                        colorScheme: colorScheme
                    )
                    .accessibilityLabel(
                        L10n.f("menubar.a11y.unread_count", language: lang, Int(store.snapshot.unreadCount))
                    )
            }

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
        .padding(.top, 12)
    }

    @ViewBuilder
    private func headerActionCluster(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        let actionRow = HStack(spacing: 1) {
            if !store.snapshot.accounts.isEmpty {
                TactileIconButton(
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

                Menu {
                    InboxFilterMenuContent(store: store, language: lang)
                } label: {
                    HoverCircleMenuLabel(
                        systemImage: store.hasActiveFilters
                            ? "line.3.horizontal.decrease.circle.fill"
                            : "line.3.horizontal.decrease",
                        isActive: store.hasActiveFilters
                    )
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .help(L10n.t("nav.filters", language: lang))
                .accessibilityLabel(L10n.t("nav.filters", language: lang))

                TactileIconButton(
                    systemImage: "arrow.clockwise",
                    isDisabled: store.syncProgress.inProgress,
                    helpText: L10n.t("action.refresh", language: lang)
                ) {
                    Task { await store.refreshNow(force: true) }
                }
            }

            TactileIconButton(
                systemImage: "macwindow",
                helpText: L10n.t("action.open_window", language: lang)
            ) {
                store.onOpenMainWindow?()
            }
        }
        .padding(.horizontal, 3)
        .padding(.vertical, 2)
        .forgeCueGlassCapsule(
            interactive: true,
            reduceTransparency: reduceTransparency,
            increasedContrast: increased,
            colorScheme: colorScheme
        )

        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            GlassEffectContainer(spacing: 6) {
                actionRow
            }
        } else {
            actionRow
        }
        #else
        actionRow
        #endif
    }

    private func inlineSearchField(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)

        return HStack(spacing: 7) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(.secondary)

            TextField(
                L10n.t("search.placeholder", language: lang),
                text: $store.searchText
            )
            .textFieldStyle(.plain)
            .font(.system(size: 12.5))
            .focused($isSearchFocused)

            Button {
                closeSearch()
            } label: {
                Image(systemName: "xmark.circle.fill")
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
                    .frame(width: 20, height: 20)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(L10n.t("action.dismiss", language: lang))
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 7)
        .forgeCueGlassCapsule(
            interactive: true,
            reduceTransparency: reduceTransparency,
            increasedContrast: increased,
            colorScheme: colorScheme
        )
        .overlay(
            Capsule()
                .strokeBorder(
                    isSearchFocused ? Color.accentColor.opacity(0.75) : Color.clear,
                    lineWidth: isSearchFocused ? 1.5 : 0
                )
        )
    }

    // MARK: - Scrollable Inset Card Stream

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
                    .padding(.horizontal, 12)
                    .padding(.top, 6)
                    .padding(.bottom, 12)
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
                    InsetSurfaceCard(cornerRadius: 14) {
                        HStack(spacing: 8) {
                            Image(systemName: "exclamationmark.triangle.fill")
                                .foregroundStyle(.red)
                            Text("\(L10n.errorTitle(acctErr.kind, language: lang)): \(L10n.errorDescription(acctErr.kind, language: lang))")
                                .font(.callout)
                                .foregroundStyle(.primary)
                            Spacer(minLength: 0)
                        }
                        .padding(12)
                    }
                } else if store.config.ui.groupBy == "REPOSITORY" {
                    ForEach(acctSection.repoSections) { repoSection in
                        repositoryCardGroup(
                            account: account,
                            repoSection: repoSection,
                            lang: lang
                        )
                    }
                } else {
                    InsetSurfaceCard(cornerRadius: 14) {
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

        return VStack(alignment: .leading, spacing: 5) {
            // Calm eyebrow header sitting cleanly above the rounded card (no grey slab, no double rules)
            HStack(spacing: 6) {
                Button {
                    toggleCollapse(&store.collapsedRepoKeys, id: repoSection.id)
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                            .font(.system(size: 9.5, weight: .bold))
                            .foregroundStyle(.tertiary)
                            .frame(width: 10)

                        if let ownerUrl = repoSection.notifications.first?.repoOwnerAvatarUrl {
                            CircularAvatarView(
                                urlString: ownerUrl,
                                seed: repoSection.repoFullName,
                                size: 16
                            )
                        }

                        Text(repoSection.repoFullName)
                            .font(.system(size: 11.5, weight: .semibold))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)

                        Text("\(repoSection.notifications.count)")
                            .font(.system(size: 11, weight: .medium).monospacedDigit())
                            .foregroundStyle(.tertiary)
                    }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Spacer(minLength: 6)

                if hasUnread {
                    HStack(spacing: 1) {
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
                    .opacity(isRepoHovered ? 1.0 : 0.45)
                }
            }
            .padding(.horizontal, 6)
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
                InsetSurfaceCard(cornerRadius: 14) {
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
                        .fill(Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.065))
                        .frame(height: 0.5)
                        // Pixel-exact leading alignment beneath Title text:
                        // 4pt row pad + 10pt inner leading + 6pt dot + 5pt gap + 26pt badge + 10pt gap = 61pt
                        .padding(.leading, 61)
                        .padding(.trailing, 14)
                }
            }
        }
        .padding(.vertical, 4)
    }

    // MARK: - Floating Liquid Glass Bottom Utility Bar (Zero Hard Wall)

    @ViewBuilder
    private func floatingFooterBar(lang: AppLanguage) -> some View {
        let canRefresh = !store.snapshot.accounts.isEmpty && !store.syncProgress.inProgress
        let increased = (contrast == .increased)

        let footerRow = HStack(spacing: 8) {
            // Left: floating Liquid Glass sync/account status pill (uniform 30pt capsule height)
            Button {
                Task { await store.refreshNow(force: true) }
            } label: {
                HStack(spacing: 6) {
                    Circle()
                        .fill(footerStatusColor)
                        .frame(width: 7, height: 7)
                    Text(footerStatusText(lang: lang))
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundStyle(isFooterStatusHovered && canRefresh ? .primary : .secondary)
                        .lineLimit(1)
                }
                .padding(.horizontal, 11)
                .frame(height: 30)
                .forgeCueGlassCapsule(
                    interactive: canRefresh,
                    reduceTransparency: reduceTransparency,
                    increasedContrast: increased,
                    colorScheme: colorScheme
                )
            }
            .buttonStyle(TactilePressButtonStyle())
            .disabled(!canRefresh)
            .onHover { hovering in
                isFooterStatusHovered = hovering
            }
            .help(L10n.t("action.refresh", language: lang))

            Spacer(minLength: 6)

            if store.snapshot.unreadCount > 0 {
                Button {
                    Task { await store.markAllRead() }
                } label: {
                    Text(L10n.t("action.mark_all_read", language: lang))
                        .font(.system(size: 11.5, weight: .medium))
                        .foregroundStyle(isMarkAllHovered ? .primary : .secondary)
                        .padding(.horizontal, 11)
                        .frame(height: 30)
                        .forgeCueGlassCapsule(
                            interactive: true,
                            reduceTransparency: reduceTransparency,
                            increasedContrast: increased,
                            colorScheme: colorScheme
                        )
                }
                .buttonStyle(TactilePressButtonStyle())
                .onHover { hovering in
                    isMarkAllHovered = hovering
                }
            }

            HStack(spacing: 1) {
                TactileIconButton(
                    systemImage: "gearshape",
                    helpText: L10n.t("menu.settings", language: lang)
                ) {
                    store.openSettings(pane: nil)
                }

                Menu {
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
                } label: {
                    HoverCircleMenuLabel(systemImage: "ellipsis")
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .help(L10n.t("menu.more", language: lang))
                .accessibilityLabel(L10n.t("menu.more", language: lang))
            }
            .padding(.horizontal, 3)
            .frame(height: 30)
            .forgeCueGlassCapsule(
                interactive: true,
                reduceTransparency: reduceTransparency,
                increasedContrast: increased,
                colorScheme: colorScheme
            )
        }
        .padding(.horizontal, 12)
        .padding(.top, 10)
        .padding(.bottom, 10)
        .background(edgeFeatherScrim(topToBottom: false))

        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            GlassEffectContainer(spacing: 8) {
                footerRow
            }
        } else {
            footerRow
        }
        #else
        footerRow
        #endif
    }

    private var footerStatusColor: Color {
        if !store.snapshot.isOnline || store.snapshot.status == "offline" {
            return .secondary
        }
        if store.snapshot.status == "error" || store.lastErrorMessage != nil {
            return .red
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

        // Global popover shortcuts that must also work in `.accessory` menu bar mode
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
        guard let currentKey = store.popoverSelectedKey,
              let currentIdx = items.firstIndex(where: { $0.compositeKey == currentKey })
        else {
            store.popoverSelectedKey = delta > 0 ? items.first?.compositeKey : items.last?.compositeKey
            return
        }
        let nextIdx = max(0, min(items.count - 1, currentIdx + delta))
        store.popoverSelectedKey = items[nextIdx].compositeKey
    }

    private func toggleCollapse(_ set: inout Set<String>, id: String) {
        if set.contains(id) { set.remove(id) } else { set.insert(id) }
    }
}
