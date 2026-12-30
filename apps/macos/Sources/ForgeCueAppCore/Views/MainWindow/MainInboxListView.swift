import AppKit
import ForgeCueFFI
import SwiftUI

// MARK: - Column 2: Apple Mail + Reminders Notification List & Context Menus

extension MainInboxView {
    private var selectedAccountError: (account: FfiAccount, error: FfiErrorInfo)? {
        guard case .account(let aid) = store.sidebarSelection,
              let acct = store.account(for: aid),
              let err = store.bucket(for: aid)?.error
        else { return nil }
        return (acct, err)
    }

    func contentColumn(lang: AppLanguage) -> some View {
        ZStack(alignment: .bottom) {
            listBody(lang: lang)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .safeAreaInset(edge: .top, spacing: 0) {
                    let showAccountErrorRibbon = selectedAccountError != nil
                        && (!store.visibleNotifications.isEmpty || store.hasActiveMainSearch || store.activeFilterCount > 0)
                    if store.needsSsoBanner || store.lastErrorMessage != nil || store.activeFilterCount > 0 || showAccountErrorRibbon {
                        VStack(spacing: 6) {
                            if let acctErr = selectedAccountError, showAccountErrorRibbon {
                                accountInlineErrorRibbon(account: acctErr.account, error: acctErr.error, lang: lang)
                            }
                            if store.activeFilterCount > 0 {
                                activeFilterRibbon(lang: lang)
                            }
                            if store.needsSsoBanner || store.lastErrorMessage != nil {
                                InboxBannerStack(store: store, language: lang, compact: true)
                            }
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                    }
                }

            if let toast = store.transientToast {
                TransientToastPill(
                    toast: toast,
                    language: lang,
                    onGlassSurface: false,
                    onUndo: { id in store.undoPendingCommit(id: id) },
                    onDismiss: { store.dismissTransientStatus() }
                )
                .padding(.bottom, 14)
            }
        }
    }

    private func accountInlineErrorRibbon(account: FfiAccount, error: FfiErrorInfo, lang: AppLanguage) -> some View {
        let shape = RoundedRectangle(cornerRadius: 10, style: .continuous)
        return HStack(spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .font(.callout.weight(.semibold))
                .foregroundStyle(
                    colorScheme == .light
                        ? Color.orange.mix(with: .black, by: 0.12)
                        : Color.orange.mix(with: .white, by: 0.14)
                )
                .accessibilityHidden(true)
            Text("\(L10n.errorTitle(error.kind, language: lang)): \(L10n.errorDescription(error.kind, language: lang))")
                .font(.callout)
                .foregroundStyle(.primary)
                .lineLimit(2)
            Spacer(minLength: 4)
            if error.kind == "BAD_CREDENTIALS" || error.kind == "MISSING_SCOPES" {
                Button(L10n.t("accounts.reauthenticate", language: lang)) {
                    store.presentAddAccountSheet(
                        forge: account.forge,
                        hostname: account.hostname,
                        host: .settings
                    )
                }
                .controlSize(.small)
            } else {
                Button(L10n.t("action.retry", language: lang)) {
                    Task { await store.refreshNow(force: true) }
                }
                .controlSize(.small)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 7)
        .background(Color.orange.opacity(colorScheme == .dark ? 0.20 : 0.11), in: shape)
        .overlay(
            shape.strokeBorder(
                Color.orange.opacity(contrast == .increased ? 0.65 : (colorScheme == .dark ? 0.36 : 0.28)),
                lineWidth: contrast == .increased ? 1 : 0.5
            )
        )
    }

    /// Standard inline material ribbon (avoids stacking a Liquid Glass capsule right under the toolbar).
    private func activeFilterRibbon(lang: AppLanguage) -> some View {
        let shape = RoundedRectangle(cornerRadius: 10, style: .continuous)
        return HStack(spacing: 8) {
            Image(systemName: "line.3.horizontal.decrease.circle.fill")
                .foregroundStyle(Color.accentColor)
                .accessibilityHidden(true)
            Text(L10n.plural("filters.active_summary", count: store.activeFilterCount, language: lang))
                .font(.callout.weight(.medium))
                .foregroundStyle(.primary)
            Spacer()
            Button(L10n.t("filters.clear_all_ellipsis", language: lang)) {
                store.requestClearAllFilters(host: .mainWindow, undoManager: undoManager)
            }
            .controlSize(.small)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(
            reduceTransparency
                ? AnyShapeStyle(Color(nsColor: .controlBackgroundColor))
                : AnyShapeStyle(.regularMaterial),
            in: shape
        )
        .overlay(
            shape.strokeBorder(
                Color.primary.opacity(contrast == .increased ? 0.42 : (colorScheme == .dark ? 0.14 : 0.10)),
                lineWidth: contrast == .increased ? 1 : 0.5
            )
        )
    }

    @ViewBuilder
    private func listBody(lang: AppLanguage) -> some View {
        if store.visibleNotifications.isEmpty {
            if let acctErr = selectedAccountError, !store.hasActiveMainSearch && store.activeFilterCount == 0 {
                ContentUnavailableView {
                    Label(L10n.errorTitle(acctErr.error.kind, language: lang), systemImage: "exclamationmark.triangle")
                } description: {
                    Text(L10n.errorDescription(acctErr.error.kind, language: lang))
                } actions: {
                    if acctErr.error.kind == "BAD_CREDENTIALS" || acctErr.error.kind == "MISSING_SCOPES" {
                        Button(L10n.t("accounts.reauthenticate", language: lang)) {
                            store.presentAddAccountSheet(
                                forge: acctErr.account.forge,
                                hostname: acctErr.account.hostname,
                                host: .settings
                            )
                        }
                        .buttonStyle(.borderedProminent)
                    } else {
                        Button(L10n.t("action.retry", language: lang)) {
                            Task { await store.refreshNow(force: true) }
                        }
                    }
                }
            } else {
                InboxEmptyStateView(
                    store: store,
                    language: lang,
                    searchQuery: store.mainSearchText,
                    isFiltered: store.activeFilterCount > 0,
                    addAccountHost: .mainWindow,
                    confirmationHost: .mainWindow,
                    emptyDestinationTitle: store.sidebarSelection == .inbox ? nil : currentWindowTitle(lang: lang),
                    onClearSearch: {
                        store.clearMainSearchOnly()
                        isSearchPresented = false
                        focusInboxList()
                    }
                )
            }
        } else {
            let showGrouped = store.config.ui.groupBy != "DATE"
            let hideRedundantSingleContainerHeader: Bool = {
                guard store.groupedVisibleSections.count == 1,
                      let onlySection = store.groupedVisibleSections.first
                else { return false }
                switch store.sidebarSelection {
                case .container:
                    return onlySection.groupBy == "REPOSITORY"
                case .account:
                    return onlySection.groupBy == "ACCOUNT"
                default:
                    return false
                }
            }()

            // Avoid `Section(header:)` inside macOS 26/27 `List(.inset)` because AppKit attaches
            // floating `NSBannerView` group rows (`floatsGroupRows = true`) whose opaque backdrop
            // clips rows and collides with the top scroll-edge seam. Non-selectable header rows
            // preserve full native `NSTableView` selection, keyboard navigation, and swipe actions
            // with zero overlap or floating-header artifacts.
            List(selection: $store.selectedNotificationKeys) {
                if showGrouped {
                    ForEach(Array(store.groupedVisibleSections.enumerated()), id: \.element.id) { sectionIdx, section in
                        if !hideRedundantSingleContainerHeader {
                            mainRepoSectionHeader(
                                section: section,
                                isFirstSection: sectionIdx == 0,
                                lang: lang
                            )
                            .id("section:\(section.id)")
                            .selectionDisabled(true)
                            .listRowSeparator(.hidden)
                            .listRowInsets(EdgeInsets(
                                top: sectionIdx == 0 ? 6 : 16,
                                leading: 16,
                                bottom: 2,
                                trailing: 16
                            ))
                        }

                        ForEach(Array(section.notifications.enumerated()), id: \.element.compositeKey) { rowIdx, notif in
                            MailNotificationRowView(
                                store: store,
                                notification: notif,
                                account: store.account(for: notif.accountId),
                                actionFailure: store.actionFailure(for: notif.compositeKey),
                                showInlineRepo: section.groupBy != "REPOSITORY"
                            )
                            .id(notif.compositeKey)
                            .tag(notif.compositeKey)
                            .listRowSeparator(.hidden, edges: .top)
                            .listRowSeparator(
                                rowIdx == section.notifications.count - 1 ? .hidden : .visible,
                                edges: .bottom
                            )
                        }
                    }
                } else {
                    ForEach(Array(store.visibleNotifications.enumerated()), id: \.element.compositeKey) { rowIdx, notif in
                        MailNotificationRowView(
                            store: store,
                            notification: notif,
                            account: store.account(for: notif.accountId),
                            actionFailure: store.actionFailure(for: notif.compositeKey),
                            showInlineRepo: true
                        )
                        .id(notif.compositeKey)
                        .tag(notif.compositeKey)
                        .listRowSeparator(.hidden, edges: .top)
                        .listRowSeparator(
                            rowIdx == store.visibleNotifications.count - 1 ? .hidden : .visible,
                            edges: .bottom
                        )
                    }
                }
            }
            // Only swap `NSTableView` structure when toggling flat DATE vs grouped list;
            // never tear down scroll position or focus on sync, triage, or search typing.
            .id(store.config.ui.groupBy == "DATE")
            .focused($isInboxListFocused)
            .listStyle(.inset)
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            .forgeCueScrollEdge(.top, soft: true)
            .contextMenu(forSelectionType: String.self) { keys in
                listSelectionContextMenu(keys: keys, lang: lang)
            } primaryAction: { keys in
                let items = store.notifications(forKeys: keys)
                store.openNotifications(items)
            }
            .onCopyCommand {
                let items = store.selectedNotifications
                guard !items.isEmpty else { return [] }
                let text = items
                    .map { NotificationTransferItem(notification: $0).copyableString }
                    .joined(separator: "\n")
                return [NSItemProvider(object: text as NSString)]
            }
            .onDeleteCommand {
                store.markSelectedAsDone(undoManager: undoManager)
            }
            .onKeyPress(.return) {
                guard !store.selectedNotifications.isEmpty else { return .ignored }
                store.openSelectedNotification()
                return .handled
            }
        }
    }

    @ViewBuilder
    private func listSelectionContextMenu(keys: Set<String>, lang: AppLanguage) -> some View {
        let items = store.notifications(forKeys: keys)
        if !items.isEmpty {
            let isBatch = items.count > 1
            let single = items.count == 1 ? items[0] : nil
            let unreadItems = items.filter(\.unread)
            let safeDoneItems = items.filter {
                let acct = store.account(for: $0.accountId)
                return PresentationMapping.canMarkAsDone($0, account: acct) && !PresentationMapping.isDestructiveDone(acct)
            }
            let destructiveItems = items.filter {
                let acct = store.account(for: $0.accountId)
                return PresentationMapping.canMarkAsDone($0, account: acct) && PresentationMapping.isDestructiveDone(acct)
            }
            let unsubItems = items.filter { store.account(for: $0.accountId)?.capabilities.unsubscribeThread == true }
            let resolveItems = items.filter { store.account(for: $0.accountId)?.capabilities.remoteResolve == true }

            Button {
                store.openNotifications(items)
            } label: {
                Label(
                    isBatch
                        ? L10n.plural("action.open_count_in_browser", count: items.count, language: lang)
                        : L10n.t("action.open_in_browser", language: lang),
                    systemImage: "arrow.up.right.square"
                )
            }

            Button {
                store.copyShareableLinks(items)
            } label: {
                Label(
                    L10n.t(isBatch ? "action.copy_links" : "action.copy_link", language: lang),
                    systemImage: "link"
                )
            }

            if let single, let shareUrl = NotificationTransferItem(notification: single).url {
                ShareLink(item: shareUrl, subject: Text(single.title)) {
                    Label(L10n.t("action.share", language: lang), systemImage: "square.and.arrow.up")
                }
            }

            if !unreadItems.isEmpty || !safeDoneItems.isEmpty || !resolveItems.isEmpty {
                Divider()
            }

            if !unreadItems.isEmpty {
                Button {
                    store.markNotificationsAsRead(unreadItems)
                } label: {
                    Label(
                        isBatch
                            ? L10n.plural("action.mark_read_count", count: unreadItems.count, language: lang)
                            : L10n.t("action.mark_read", language: lang),
                        systemImage: "envelope.open"
                    )
                }
            }

            if !safeDoneItems.isEmpty {
                let safeBatch = L10n.batchDonePresentation(
                    items: safeDoneItems,
                    accountFor: store.account(for:),
                    language: lang
                )
                Button {
                    store.requestMarkNotificationsAsDone(safeDoneItems, host: .mainWindow, undoManager: undoManager)
                } label: {
                    Label(safeBatch.label, systemImage: safeBatch.symbolName)
                }
            }

            if !resolveItems.isEmpty {
                Button {
                    store.requestResolveNotifications(resolveItems, undoManager: undoManager)
                } label: {
                    Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
                }
            }

            if !unsubItems.isEmpty || !destructiveItems.isEmpty {
                Divider()

                if !unsubItems.isEmpty {
                    Button(role: .destructive) {
                        store.requestUnsubscribeNotifications(unsubItems, undoManager: undoManager)
                    } label: {
                        Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                    }
                }

                if !destructiveItems.isEmpty {
                    Button(role: .destructive) {
                        store.requestMarkNotificationsAsDone(destructiveItems, host: .mainWindow, undoManager: undoManager)
                    } label: {
                        Label(
                            destructiveItems.count > 1
                                ? L10n.plural("action.delete_remote_count", count: destructiveItems.count, language: lang)
                                : L10n.doneActionLabel(doneSemantics: "delete_remote", language: lang),
                            systemImage: "trash"
                        )
                    }
                }
            }
        }
    }

    private func sectionDisplayTitle(_ section: RepoNotificationSection, lang: AppLanguage) -> String {
        switch section.groupBy {
        case "URGENCY":
            return L10n.urgencyLabel(section.repoFullName, language: lang)
        case "SOURCE_CATEGORY":
            if let cat = section.sourceCategory {
                return L10n.sourceCategoryTitle(cat, language: lang)
            }
            return PresentationMapping.displayContainerName(section.repoFullName)
        case "ACCOUNT":
            if let aid = section.accountId, let acct = store.account(for: aid) {
                return PresentationMapping.displayAccountHandle(acct)
            }
            return PresentationMapping.displayContainerName(section.repoFullName)
        default:
            return PresentationMapping.displayContainerName(section.repoFullName)
        }
    }

    private func mainRepoSectionHeader(
        section: RepoNotificationSection,
        isFirstSection: Bool,
        lang: AppLanguage
    ) -> some View {
        let _ = isFirstSection
        let account = section.accountId.flatMap { store.account(for: $0) }
        let hasUnread = section.unreadCount > 0
        let isRevealed = (hoveredRepoSectionId == section.id)
        let supportsRepoActions = (section.groupBy == "REPOSITORY" && section.accountId != nil)
        let allowSafeBulkDone = PresentationMapping.isSafeForAutoDone(account)
        let bulkDoneKey = account?.capabilities.doneSemantics == "local_dismiss"
            ? "action.mark_group_dismiss"
            : "action.mark_group_done"
        let bulkDoneSymbol = L10n.doneActionSymbol(capabilities: account?.capabilities)
        let repoInFlight = section.accountId.map { store.inFlightRepoKeys.contains("\($0):\(section.repoFullName)") } ?? false

        return HStack(spacing: 6) {
            Text(sectionDisplayTitle(section, lang: lang))
                .font(.callout.weight(.semibold))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.tail)

            if let subtitle = section.subtitle, !subtitle.isEmpty, section.groupBy != "REPOSITORY" {
                Text("· \(subtitle)")
                    .font(.caption)
                    .foregroundStyle(.tertiary)
                    .lineLimit(1)
            }

            Text("\(section.notifications.count)")
                .font(.caption.weight(.medium).monospacedDigit())
                .foregroundStyle(.tertiary)
                .fixedSize()

            Spacer(minLength: 6)

            if hasUnread, supportsRepoActions, isRevealed, let aid = section.accountId {
                HStack(spacing: 2) {
                    if allowSafeBulkDone {
                        CompactHoverIconButton(
                            systemImage: bulkDoneSymbol,
                            helpText: L10n.groupDoneActionTooltip(capabilities: account?.capabilities, language: lang),
                            accessibilityLabel: L10n.t(bulkDoneKey, language: lang),
                            symbolSize: 11.5,
                            symbolWeight: .semibold,
                            isDisabled: repoInFlight
                        ) {
                            store.requestMarkRepository(
                                accountId: aid,
                                repoFullName: section.repoFullName,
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
                            accountId: aid,
                            repoFullName: section.repoFullName,
                            asDone: false,
                            undoManager: undoManager
                        )
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, minHeight: 28, alignment: .leading)
        .contentShape(Rectangle())
        .onHover { hovering in
            hoveredRepoSectionId = hovering ? section.id : (hoveredRepoSectionId == section.id ? nil : hoveredRepoSectionId)
        }
        .contextMenu {
            if hasUnread, supportsRepoActions, let aid = section.accountId {
                if allowSafeBulkDone {
                    Button {
                        store.requestMarkRepository(
                            accountId: aid,
                            repoFullName: section.repoFullName,
                            asDone: true,
                            undoManager: undoManager
                        )
                    } label: {
                        Label(L10n.t(bulkDoneKey, language: lang), systemImage: bulkDoneSymbol)
                    }
                }

                Button {
                    store.requestMarkRepository(
                        accountId: aid,
                        repoFullName: section.repoFullName,
                        asDone: false,
                        undoManager: undoManager
                    )
                } label: {
                    Label(L10n.t("action.mark_group_read", language: lang), systemImage: "envelope.open")
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
        .modifier(ConditionalA11yAction(
            enabled: hasUnread && supportsRepoActions,
            title: L10n.t("action.mark_group_read", language: lang)
        ) {
            guard let aid = section.accountId else { return }
            store.requestMarkRepository(accountId: aid, repoFullName: section.repoFullName, asDone: false, undoManager: undoManager)
        })
        .modifier(ConditionalA11yAction(
            enabled: hasUnread && supportsRepoActions && allowSafeBulkDone,
            title: L10n.t(bulkDoneKey, language: lang)
        ) {
            guard let aid = section.accountId else { return }
            store.requestMarkRepository(accountId: aid, repoFullName: section.repoFullName, asDone: true, undoManager: undoManager)
        })
    }
}
