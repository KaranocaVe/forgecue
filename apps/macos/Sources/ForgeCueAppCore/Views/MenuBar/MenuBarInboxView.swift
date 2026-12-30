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
/// - Lazy popover querying gated on `store.isPopoverOpen` (`onAppear` / `onDisappear`).
public struct MenuBarInboxView: View {
    @Bindable var store: AppStore

    @State var isSearchExpanded: Bool = false
    @State var hoveredRepoKey: String?
    @FocusState var isContainerFocused: Bool
    @FocusState var isSearchFocused: Bool

    @Environment(\.dismiss) var dismiss
    @Environment(\.colorScheme) var colorScheme
    @Environment(\.colorSchemeContrast) var contrast
    @Environment(\.accessibilityReduceMotion) var reduceMotion
    @Environment(\.accessibilityReduceTransparency) var reduceTransparency
    @Environment(\.controlActiveState) var controlActiveState
    @Environment(\.undoManager) var undoManager

    public init(store: AppStore) {
        self.store = store
    }

    private var adaptiveHeight: CGFloat {
        let bannerExtra: CGFloat = (store.needsSsoBanner ? 48 : 0) + (store.lastErrorMessage != nil ? 48 : 0)
        let base: CGFloat
        if store.snapshot.accounts.isEmpty {
            base = 340
        } else if isSearchExpanded || store.hasActivePopoverSearch || store.activeFilterCount > 0 {
            // Keep height steady while typing or filtering so the popover never jumps per keystroke.
            base = 540
        } else {
            let count = store.visiblePopoverItems.count
            let hasErrorCards = store.popoverAccountSections.contains(where: { $0.error != nil })
            if count == 0 && !hasErrorCards {
                base = 360
            } else if count <= 2 && !hasErrorCards {
                base = 440
            } else {
                base = 560
            }
        }
        return min(620, base + bannerExtra)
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
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.16), value: adaptiveHeight)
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
            InboxKeyboardShortcutRouter.dispatch(
                press,
                store: store,
                context: buildPopoverCommandContext(lang: lang),
                isTextInputFocused: isSearchFocused,
                undoManager: undoManager,
                hasActiveFilters: store.hasActivePopoverFilters,
                onDismissSurface: dismissPopover,
                onToggleExpand: {
                    guard let key = store.popoverSelectedKey else { return false }
                    toggleExpanded(key)
                    return true
                }
            )
        }
        .registerForgeCueWindow(.popover, in: store.windowRegistry)
        .modifier(HostScopedConfirmationModifier(store: store, host: .menuBarPopover))
        .focusedSceneValue(\.focusSearchAction) {
            openSearch()
        }
        .focusedSceneValue(\.inboxCommandContext, buildPopoverCommandContext(lang: lang))
        .onChange(of: controlActiveState) { _, state in
            if state != .key {
                hoveredRepoKey = nil
            }
        }
        .onAppear {
            store.isPopoverOpen = true
            store.isMenuBarPopoverActive = true
            store.onSwiftUIDismissMenuBarPopover = {
                dismiss()
            }
            store.handleSurfaceFocused()
            if !store.popoverSearchText.isEmpty {
                isSearchExpanded = true
            } else {
                isContainerFocused = true
            }
        }
        .onDisappear {
            store.isMenuBarPopoverActive = false
            store.isPopoverOpen = false
            store.onSwiftUIDismissMenuBarPopover = nil
            hoveredRepoKey = nil
            if store.pendingRemoteDelete?.host == .menuBarPopover {
                store.pendingRemoteDelete = nil
            }
            if store.pendingConfirmation?.host == .menuBarPopover {
                store.pendingConfirmation = nil
            }
        }
    }

    func dismissPopover() {
        store.isMenuBarPopoverActive = false
        store.isPopoverOpen = false
        dismiss()
        store.onDismissMenuBarPopover?()
    }

    private func buildPopoverCommandContext(lang: AppLanguage) -> InboxCommandContext {
        let selected = store.selectedPopoverNotification
        let account = selected.flatMap { store.account(for: $0.accountId) }
        let canDone = selected.map { PresentationMapping.canMarkAsDone($0) } ?? false
        let doneLabel = selected.map { L10n.doneActionLabel(eligibility: $0.eligibility, language: lang) }
            ?? L10n.t("action.mark_done", language: lang)
        let doneSymbol = selected.map { L10n.doneActionSymbol(eligibility: $0.eligibility) } ?? "checkmark"

        let isRepoGrouped = (store.config.ui.groupBy == "REPOSITORY")
        let repoUnread = isRepoGrouped && (selected.map { item in
            store.visiblePopoverItems.contains {
                $0.accountId == item.accountId && $0.repoFullName == item.repoFullName && $0.unread
            }
        } ?? false)
        let repoAllowSafeDone = repoUnread && PresentationMapping.isSafeForAutoDone(account)

        return InboxCommandContext(
            host: .menuBarPopover,
            selectedCount: selected == nil ? 0 : 1,
            canOpen: selected != nil,
            canCopy: selected != nil,
            canMarkRead: selected?.eligibility.canMarkRead == true,
            canMarkDone: canDone,
            doneLabel: doneLabel,
            doneSymbol: doneSymbol,
            canUnsubscribe: selected?.eligibility.canUnsubscribe == true,
            canResolve: selected?.eligibility.canResolve == true,
            canMarkRepoRead: repoUnread,
            canMarkRepoDone: repoAllowSafeDone,
            repoDoneUsesDismiss: account?.capabilities.doneSemantics == "local_dismiss",
            selectedRepoLabel: isRepoGrouped ? selected.map { PresentationMapping.displayContainerName(for: $0) } : nil,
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
                guard !isSearchFocused, let notif = store.selectedPopoverNotification, notif.eligibility.canMarkRead else { return }
                Task { await store.markAsRead(accountId: notif.accountId, ids: [notif.id]) }
            },
            markSelectedDone: {
                guard !isSearchFocused, let notif = store.selectedPopoverNotification else { return }
                store.requestMarkNotificationsAsDone([notif], host: .menuBarPopover, undoManager: undoManager)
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

        VStack(spacing: 0) {
            headerChrome(lang: lang)

            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(colorScheme == .dark ? 0.35 : 0.45))
                .frame(height: 0.5)

            Group {
                if store.popoverItems.isEmpty {
                    GeometryReader { geo in
                        ScrollView {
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
                            .frame(maxWidth: .infinity, minHeight: geo.size.height)
                        }
                        .forgeCueScrollEdge([.top, .bottom], soft: true)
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
                    .forgeCueScrollEdge([.top, .bottom], soft: true)
                }
            }
            .clipped()

            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(colorScheme == .dark ? 0.35 : 0.45))
                .frame(height: 0.5)

            capsuleFooter(lang: lang)
        }
    }

    // MARK: - Search & Keyboard Navigation Helpers

    func openSearch() {
        if isSearchExpanded {
            isSearchFocused = true
            return
        }
        if reduceMotion {
            isSearchExpanded = true
        } else {
            withAnimation(.easeOut(duration: 0.14)) {
                isSearchExpanded = true
            }
        }
    }

    func closeSearch() {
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

    func toggleExpanded(_ key: String) {
        // Always sync keyboard selection to the inspected row so subsequent shortcuts target the visible card.
        store.popoverSelectedKey = key
        store.expandedPopoverNotificationKey = (store.expandedPopoverNotificationKey == key) ? nil : key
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

    func toggleCollapse(_ set: inout Set<String>, id: String) {
        if set.contains(id) {
            set.remove(id)
        } else {
            set.insert(id)
        }
    }
}
