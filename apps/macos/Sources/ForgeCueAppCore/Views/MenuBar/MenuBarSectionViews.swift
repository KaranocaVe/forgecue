import ForgeCueFFI
import SwiftUI

// MARK: - Menu Bar Popover Account, Repository & Generalized Group Sections

extension MenuBarInboxView {
    func accountErrorCard(account: FfiAccount, error: FfiErrorInfo, lang: AppLanguage) -> some View {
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
        case "DATE":
            return PresentationMapping.formatDateGroup(group.repoFullName, language: lang, now: store.relativeClockDate)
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

    func generalizedPopoverGroup(group: RepoNotificationSection, lang: AppLanguage) -> some View {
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
    func accountSectionView(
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

            if store.shouldShowPopoverAccountBody(accountId: account.id, showAccountHeader: showAccountHeader) {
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
                        .foregroundStyle(PresentationMapping.adaptiveForgeTint(account.forge, colorScheme: colorScheme))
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
        let isRevealed = (hoveredRepoKey == repoSection.id)
        let allowSafeBulkDone = PresentationMapping.isSafeForAutoDone(account)
        let bulkDoneKey = account.capabilities.doneSemantics == "local_dismiss"
            ? "action.mark_group_dismiss"
            : "action.mark_group_done"
        let bulkDoneSymbol = L10n.doneActionSymbol(capabilities: account.capabilities)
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
                    .frame(minHeight: 28)
                    .contentShape(Rectangle())
                }
                .buttonStyle(TactilePressButtonStyle())
                .accessibilityAddTraits(.isHeader)
                .accessibilityValue(L10n.t(collapsed ? "a11y.collapsed" : "a11y.expanded", language: lang))
                .modifier(ConditionalA11yAction(
                    enabled: hasUnread,
                    title: L10n.t("action.mark_group_read", language: lang)
                ) {
                    store.requestMarkRepository(
                        accountId: account.id,
                        repoFullName: repoSection.repoFullName,
                        asDone: false,
                        undoManager: undoManager
                    )
                })
                .modifier(ConditionalA11yAction(
                    enabled: hasUnread && allowSafeBulkDone,
                    title: L10n.t(bulkDoneKey, language: lang)
                ) {
                    store.requestMarkRepository(
                        accountId: account.id,
                        repoFullName: repoSection.repoFullName,
                        asDone: true,
                        undoManager: undoManager
                    )
                })

                Spacer(minLength: 6)

                if hasUnread && isRevealed {
                    HStack(spacing: 2) {
                        if allowSafeBulkDone {
                            CompactHoverIconButton(
                                systemImage: bulkDoneSymbol,
                                helpText: L10n.groupDoneActionTooltip(capabilities: account.capabilities, language: lang),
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
                }
            }
            .frame(minHeight: 28)
            .padding(.horizontal, 4)
            .contentShape(Rectangle())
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

    func notificationCardBody(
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
                        isSearchFocused = false
                        isContainerFocused = true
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
}
