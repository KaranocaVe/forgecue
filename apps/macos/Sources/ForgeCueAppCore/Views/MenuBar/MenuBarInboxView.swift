import AppKit
import ForgeCueFFI
import SwiftUI

/// Genuine macOS 26/27 Liquid Glass Menu Bar Window (`MenuBarExtra(..., style: .window)`).
///
/// Consumes pre-cached `store.popoverItems` and `store.popoverAccountSections` with zero
/// FFI work inside `body`, supports full keyboard navigation (`↑`/`↓`/`Return`), and shares
/// filter/banner/empty states with `MainInboxView`.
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

        VStack(spacing: 0) {
            headerBar(lang: lang)

            if !store.snapshot.accounts.isEmpty {
                VStack(spacing: 8) {
                    capsuleSearchBar(lang: lang)

                    Picker("", selection: $store.popoverScope) {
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

            if store.needsSsoBanner || store.lastErrorMessage != nil {
                InboxBannerStack(store: store, language: lang)
                    .padding(.horizontal, 14)
                    .padding(.bottom, 8)
            }

            Divider()
                .opacity(0.6)

            contentArea(lang: lang)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .forgeCueScrollEdgeTop()

            if let message = store.transientStatusMessage {
                TransientStatusStrip(message: message)
            }
        }
        .frame(width: 400, height: 540)
        .background(reduceTransparency ? Color(nsColor: .windowBackgroundColor) : Color.clear)
        .focusedSceneValue(\.focusSearchAction) {
            isSearchFocused = true
        }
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
                        InboxFilterMenuContent(store: store, language: lang)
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

    // MARK: - Content States & Keyboard-Navigable List

    @ViewBuilder
    private func contentArea(lang: AppLanguage) -> some View {
        if store.popoverAccountSections.isEmpty {
            InboxEmptyStateView(
                store: store,
                language: lang,
                isFiltered: store.hasActiveFilters || store.popoverScope != .all,
                addAccountHost: .settings
            )
        } else {
            notificationList(lang: lang)
        }
    }

    private func notificationList(lang: AppLanguage) -> some View {
        let showAccountHeader = store.snapshot.accounts.count > 1 || store.config.ui.showAccountHeader

        return List(selection: $store.popoverSelectedKey) {
            ForEach(store.popoverAccountSections) { acctSection in
                let account = acctSection.account

                if showAccountHeader {
                    accountHeader(account: account, count: acctSection.notifications.count)
                        .listRowInsets(EdgeInsets(top: 8, leading: 14, bottom: 2, trailing: 14))
                        .listRowSeparator(.hidden)
                        .listRowBackground(Color.clear)
                }

                if !store.collapsedAccountIds.contains(account.id) {
                    if let acctErr = acctSection.error {
                        Label(
                            "\(L10n.errorTitle(acctErr.kind, language: lang)): \(L10n.errorDescription(acctErr.kind, language: lang))",
                            systemImage: "exclamationmark.circle.fill"
                        )
                        .font(.subheadline)
                        .foregroundStyle(.red)
                        .listRowBackground(Color.clear)
                    } else if store.config.ui.groupBy == "REPOSITORY" {
                        ForEach(acctSection.repoSections) { repoSection in
                            Section {
                                if !store.collapsedRepoKeys.contains(repoSection.id) {
                                    ForEach(repoSection.notifications, id: \.compositeKey) { notif in
                                        popoverRow(notif: notif, account: account, showInlineRepo: false)
                                    }
                                }
                            } header: {
                                repoSectionHeader(
                                    account: account,
                                    repoName: repoSection.repoFullName,
                                    repoItems: repoSection.notifications,
                                    repoKey: repoSection.id,
                                    lang: lang
                                )
                            }
                        }
                    } else {
                        ForEach(acctSection.notifications, id: \.compositeKey) { notif in
                            popoverRow(notif: notif, account: account, showInlineRepo: true)
                        }
                    }
                }
            }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .onKeyPress(.return) {
            if let key = store.popoverSelectedKey,
               let notif = store.popoverItems.first(where: { $0.compositeKey == key })
            {
                Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
                return .handled
            }
            return .ignored
        }
    }

    private func popoverRow(notif: FfiNotification, account: FfiAccount, showInlineRepo: Bool) -> some View {
        let isExpanded = store.expandedPopoverNotificationKey == notif.compositeKey
        let isSelected = store.popoverSelectedKey == notif.compositeKey
        return NotificationRowView(
            store: store,
            notification: notif,
            account: account,
            actionFailure: store.actionFailure(for: notif.compositeKey),
            showInlineRepo: showInlineRepo,
            isCompactPopover: true,
            isSelected: isSelected,
            isExpanded: isExpanded,
            onToggleExpand: {
                store.expandedPopoverNotificationKey = isExpanded ? nil : notif.compositeKey
            }
        )
        .tag(notif.compositeKey)
        .listRowInsets(EdgeInsets(top: 2, leading: 14, bottom: 2, trailing: 12))
        .listRowBackground(Color.clear)
        .contentShape(Rectangle())
        .onTapGesture {
            Task { await store.openNotification(accountId: notif.accountId, notificationId: notif.id) }
        }
        .accessibilityAddTraits(.isButton)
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
}
