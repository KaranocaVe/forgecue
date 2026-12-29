import AppKit
import ForgeCueFFI
import SwiftUI

// MARK: - Menu Bar Popover Header, Search Field & Capsule Footer

extension MenuBarInboxView {
    func headerChrome(lang: AppLanguage) -> some View {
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
        .background(
            reduceTransparency
                ? AnyShapeStyle(Color(nsColor: .windowBackgroundColor))
                : AnyShapeStyle(.bar)
        )
        .overlay(alignment: .bottom) {
            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(colorScheme == .dark ? 0.35 : 0.45))
                .frame(height: 0.5)
        }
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

    // MARK: - Calendar / Notification Center Capsule Footer Row (Zero Hard Divider)

    func capsuleFooter(lang: AppLanguage) -> some View {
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
        .padding(.bottom, 12)
        .background(
            reduceTransparency
                ? AnyShapeStyle(Color(nsColor: .windowBackgroundColor))
                : AnyShapeStyle(.bar)
        )
        .overlay(alignment: .top) {
            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(colorScheme == .dark ? 0.35 : 0.45))
                .frame(height: 0.5)
        }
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
}
