import ForgeCueFFI
import SwiftUI

/// Native inbox view showing offline/loading/error/all-read states, SSO warning banner,
/// quick search bar, collapsible account & repository groups, and interactive notification rows.
public struct InboxView: View {
    @Bindable var model: AppModel

    public init(model: AppModel) {
        self.model = model
    }

    public var body: some View {
        let lang = model.effectiveLanguage

        VStack(spacing: 0) {
            // Search & bulk action bar
            HStack(spacing: 8) {
                HStack(spacing: 6) {
                    Image(systemName: "magnifyingglass")
                        .foregroundStyle(.secondary)
                    TextField(L10n.t("inbox.search_placeholder", language: lang), text: $model.searchText)
                        .textFieldStyle(.plain)
                        .font(.subheadline)
                    if !model.searchText.isEmpty {
                        Button {
                            model.searchText = ""
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 5)
                .forgeCueSurface(useGlass: model.useGlassDesign, cornerRadius: 8)

                if model.snapshot.unreadCount > 0 {
                    Button {
                        Task { await model.markAllRead() }
                    } label: {
                        Image(systemName: "checkmark.circle")
                    }
                    .buttonStyle(.borderless)
                    .help(L10n.t("inbox.mark_all_read", language: lang))
                    .accessibilityLabel(L10n.t("inbox.mark_all_read", language: lang))
                }
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)

            // SSO warning banner if any account reported partial-results / SSO required
            if model.snapshot.accountNotifications.contains(where: { $0.ssoRequired }) {
                HStack(spacing: 8) {
                    Image(systemName: "lock.shield")
                        .foregroundStyle(.orange)
                    Text(L10n.t("inbox.sso_banner", language: lang))
                        .font(.caption)
                    Spacer()
                    Button(L10n.t("nav.accounts", language: lang)) {
                        model.route = .accounts
                    }
                    .buttonStyle(.link)
                    .font(.caption)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(Color.orange.opacity(0.12))
            }

            Divider()

            // Main content body
            if model.snapshot.accounts.isEmpty {
                emptyWelcomeView(lang: lang)
            } else if model.snapshot.status == "offline" {
                errorStateView(
                    symbol: "wifi.slash",
                    title: L10n.errorTitle("OFFLINE", language: lang),
                    description: L10n.errorDescription("OFFLINE", language: lang)
                )
            } else if model.snapshot.status == "error", let globalErr = model.snapshot.globalError {
                errorStateView(
                    symbol: "exclamationmark.triangle.fill",
                    title: L10n.errorTitle(globalErr.kind, language: lang),
                    description: L10n.errorDescription(globalErr.kind, language: lang),
                    showAccountsAction: globalErr.kind == "BAD_CREDENTIALS" || globalErr.kind == "MISSING_SCOPES"
                )
            } else if model.snapshot.status == "loading" && model.filteredNotifications.isEmpty {
                VStack(spacing: 10) {
                    ProgressView()
                        .controlSize(.regular)
                    Text("Syncing…")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if model.filteredNotifications.isEmpty {
                VStack(spacing: 8) {
                    Image(systemName: "checkmark.seal.fill")
                        .font(.system(size: 34))
                        .foregroundStyle(.green)
                    Text(L10n.t("inbox.all_read_title", language: lang))
                        .font(.headline)
                    Text(L10n.t("inbox.all_read_subtitle", language: lang))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                }
                .padding(24)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                notificationScrollView(lang: lang)
            }
        }
    }

    @ViewBuilder
    private func notificationScrollView(lang: AppLanguage) -> some View {
        let accountsById = Dictionary(uniqueKeysWithValues: model.snapshot.accounts.map { ($0.id, $0) })
        let failuresByKey = Dictionary(
            uniqueKeysWithValues: model.snapshot.actionFailures.map { ("\($0.accountId):\($0.notificationId)", $0) }
        )
        let showAccountHeader = model.snapshot.accounts.count > 1 || model.config.ui.showAccountHeader
        let groupedByAccount = Dictionary(grouping: model.filteredNotifications, by: \.accountId)

        ScrollView {
            LazyVStack(
                alignment: .leading,
                spacing: 6,
                pinnedViews: model.config.ui.stickyRepositoryHeaders ? [.sectionHeaders] : []
            ) {
                ForEach(model.snapshot.accounts, id: \.id) { account in
                    let items = groupedByAccount[account.id] ?? []
                    let bucket = model.snapshot.accountNotifications.first(where: { $0.accountId == account.id })

                    if showAccountHeader {
                        accountHeaderRow(account: account, count: items.count, lang: lang)
                    }

                    if !model.collapsedAccountIds.contains(account.id) {
                        if let acctErr = bucket?.error {
                            HStack(spacing: 8) {
                                Image(systemName: "exclamationmark.circle.fill")
                                    .foregroundStyle(.red)
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(L10n.errorTitle(acctErr.kind, language: lang)).font(.caption.bold())
                                    Text(L10n.errorDescription(acctErr.kind, language: lang))
                                        .font(.caption2)
                                        .foregroundStyle(.secondary)
                                }
                                Spacer()
                            }
                            .padding(8)
                            .background(Color.red.opacity(0.08), in: RoundedRectangle(cornerRadius: 8))
                            .padding(.horizontal, 10)
                        } else if model.config.ui.groupBy == "REPOSITORY" {
                            let repoOrder = orderedRepositoryNames(items)
                            let byRepo = Dictionary(grouping: items, by: \.repoFullName)
                            ForEach(repoOrder, id: \.self) { repoName in
                                let repoItems = byRepo[repoName] ?? []
                                let repoKey = "\(account.id):\(repoName)"
                                Section {
                                    if !model.collapsedRepoKeys.contains(repoKey) {
                                        ForEach(repoItems, id: \.compositeKey) { notif in
                                            NotificationRowView(
                                                model: model,
                                                notification: notif,
                                                account: accountsById[notif.accountId],
                                                actionFailure: failuresByKey[notif.compositeKey],
                                                showInlineRepo: false
                                            )
                                        }
                                    }
                                } header: {
                                    repoHeaderRow(
                                        account: account,
                                        repoName: repoName,
                                        repoItems: repoItems,
                                        repoKey: repoKey,
                                        lang: lang
                                    )
                                }
                            }
                        } else {
                            ForEach(items, id: \.compositeKey) { notif in
                                NotificationRowView(
                                    model: model,
                                    notification: notif,
                                    account: accountsById[notif.accountId],
                                    actionFailure: failuresByKey[notif.compositeKey],
                                    showInlineRepo: true
                                )
                            }
                        }
                    }
                }
            }
            .padding(.vertical, 6)
        }
    }

    private func accountHeaderRow(account: FfiAccount, count: Int, lang: AppLanguage) -> some View {
        let collapsed = model.collapsedAccountIds.contains(account.id)
        return HStack(spacing: 6) {
            Button {
                if collapsed {
                    model.collapsedAccountIds.remove(account.id)
                } else {
                    model.collapsedAccountIds.insert(account.id)
                }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                    Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                        .font(.caption)
                    Text("@\(account.login)")
                        .font(.caption.weight(.semibold))
                    Text("· \(account.hostname)")
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain)
            Spacer()
            Button {
                model.openAccountShortcut("issues", accountId: account.id)
            } label: {
                Image(systemName: "smallcircle.filled.circle")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            .buttonStyle(.borderless)
            .help(L10n.t("nav.my_issues", language: lang))

            Button {
                model.openAccountShortcut("pulls", accountId: account.id)
            } label: {
                Image(systemName: "arrow.triangle.pull")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            .buttonStyle(.borderless)
            .help(L10n.t("nav.my_prs", language: lang))

            Text("\(count)")
                .font(.caption2.monospacedDigit())
                .padding(.horizontal, 6)
                .padding(.vertical, 1)
                .background(.quaternary, in: Capsule())
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 4)
    }

    private func repoHeaderRow(
        account: FfiAccount,
        repoName: String,
        repoItems: [FfiNotification],
        repoKey: String,
        lang: AppLanguage
    ) -> some View {
        let collapsed = model.collapsedRepoKeys.contains(repoKey)
        let hasUnread = repoItems.contains(where: \.unread)
        return HStack(spacing: 6) {
            Button {
                if collapsed {
                    model.collapsedRepoKeys.remove(repoKey)
                } else {
                    model.collapsedRepoKeys.insert(repoKey)
                }
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down")
                        .font(.system(size: 9))
                        .foregroundStyle(.tertiary)
                    Text(repoName)
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    Text("\(repoItems.count)")
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
            .buttonStyle(.plain)
            Spacer()
            if hasUnread {
                if account.capabilities.markAsDone {
                    Button {
                        Task { await model.markRepository(accountId: account.id, repoFullName: repoName, asDone: true) }
                    } label: {
                        Image(systemName: "checkmark.circle.badge.xmark")
                            .font(.caption)
                    }
                    .buttonStyle(.borderless)
                    .help(L10n.t("inbox.mark_repo_done", language: lang))
                }
                Button {
                    Task { await model.markRepository(accountId: account.id, repoFullName: repoName, asDone: false) }
                } label: {
                    Image(systemName: "checkmark")
                        .font(.caption)
                }
                .buttonStyle(.borderless)
                .help(L10n.t("inbox.mark_repo_read", language: lang))
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 4)
        .background(.bar)
    }

    private func emptyWelcomeView(lang: AppLanguage) -> some View {
        VStack(spacing: 12) {
            Image(systemName: "bell.badge.waveform.fill")
                .font(.system(size: 40))
                .foregroundStyle(Color.accentColor)
            Text(L10n.t("inbox.no_accounts_title", language: lang))
                .font(.title3.bold())
            Text(L10n.t("inbox.no_accounts_subtitle", language: lang))
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 320)
            Button(L10n.t("accounts.add", language: lang)) {
                model.route = .login("github")
            }
            .buttonStyle(.borderedProminent)
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func errorStateView(
        symbol: String,
        title: String,
        description: String,
        showAccountsAction: Bool = false
    ) -> some View {
        VStack(spacing: 10) {
            Image(systemName: symbol)
                .font(.system(size: 34))
                .foregroundStyle(.orange)
            Text(title).font(.headline)
            Text(description)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 320)
            if showAccountsAction {
                Button(L10n.t("nav.accounts", language: model.effectiveLanguage)) {
                    model.route = .accounts
                }
                .buttonStyle(.borderedProminent)
            }
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func orderedRepositoryNames(_ items: [FfiNotification]) -> [String] {
        var seen = Set<String>()
        var ordered: [String] = []
        for item in items where seen.insert(item.repoFullName).inserted {
            ordered.append(item.repoFullName)
        }
        return ordered
    }
}

/// Individual interactive notification row with hover action rail, copy link, and metric pills.
public struct NotificationRowView: View {
    let model: AppModel
    let notification: FfiNotification
    let account: FfiAccount?
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool

    @State private var isHovering = false

    public var body: some View {
        let lang = model.effectiveLanguage
        let monochromeGlass = model.useGlassDesign && !model.config.ui.showStatusIconColors

        HStack(alignment: .top, spacing: 10) {
            Image(systemName: PresentationMapping.subjectSymbol(
                subjectType: notification.subjectType,
                state: notification.state
            ))
            .font(.system(size: 14, weight: .semibold))
            .foregroundStyle(PresentationMapping.subjectColor(
                subjectType: notification.subjectType,
                state: notification.state,
                monochromeGlass: monochromeGlass
            ))
            .frame(width: 18, height: 18)
            .padding(.top, 2)

            VStack(alignment: .leading, spacing: 4) {
                if showInlineRepo {
                    Text(notification.repoFullName)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }

                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(PresentationMapping.formattedTitle(notification.title))
                        .font(.system(size: 13, weight: notification.unread ? .semibold : .regular))
                        .lineLimit(model.config.ui.wrapNotificationTitle ? nil : 1)
                        .foregroundStyle(notification.unread ? .primary : .secondary)

                    if model.config.ui.showNumber, !isHovering, let ident = notification.identifier {
                        Text(ident)
                            .font(.caption2.monospacedDigit())
                            .foregroundStyle(.tertiary)
                    }
                }

                HStack(spacing: 6) {
                    if let actor = notification.actorLogin {
                        Text("@\(actor)")
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                    }
                    Text(L10n.reasonTitle(notification.reason, language: lang))
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                    Text("·")
                        .font(.caption2)
                        .foregroundStyle(.tertiary)
                    Text(PresentationMapping.relativeTime(fromIso: notification.updatedAtIso, language: lang))
                        .font(.caption2)
                        .foregroundStyle(.tertiary)
                }

                if model.config.ui.showPills && model.config.settings.detailedNotifications {
                    MetricPillsView(notification: notification)
                }
            }

            Spacer(minLength: 4)

            if isHovering || actionFailure != nil {
                HStack(spacing: 4) {
                    if notification.unread {
                        if account?.capabilities.markAsDone == true {
                            Button {
                                Task { await model.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                            } label: {
                                Image(systemName: "checkmark.circle.fill")
                                    .foregroundStyle(actionFailure?.action == "mark_as_done" ? .red : .secondary)
                            }
                            .buttonStyle(.borderless)
                            .help(L10n.t("inbox.mark_done", language: lang))
                        }

                        Button {
                            Task { await model.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                        } label: {
                            Image(systemName: "checkmark")
                                .foregroundStyle(actionFailure?.action == "mark_as_read" ? .red : .secondary)
                        }
                        .buttonStyle(.borderless)
                        .help(L10n.t("inbox.mark_read", language: lang))
                    }

                    if account?.capabilities.unsubscribeThread == true {
                        Button {
                            Task { await model.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                        } label: {
                            Image(systemName: "bell.slash")
                                .foregroundStyle(actionFailure?.action == "unsubscribe" ? .red : .secondary)
                        }
                        .buttonStyle(.borderless)
                        .help(L10n.t("inbox.unsubscribe", language: lang))
                    }
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .opacity(notification.unread ? 1.0 : 0.6)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(isHovering ? Color.primary.opacity(0.06) : Color.clear)
        )
        .padding(.horizontal, 6)
        .contentShape(Rectangle())
        .onHover { hovering in
            isHovering = hovering
            if hovering {
                model.hoveredNotification = (notification.accountId, notification.id)
            } else if model.hoveredNotification?.accountId == notification.accountId
                && model.hoveredNotification?.notificationId == notification.id
            {
                model.hoveredNotification = nil
            }
        }
        .onTapGesture {
            Task { await model.openNotification(accountId: notification.accountId, notificationId: notification.id) }
        }
        .contextMenu {
            Button(L10n.t("inbox.copy_link", language: lang)) {
                Task { await model.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
            }
            if notification.unread {
                Button(L10n.t("inbox.mark_read", language: lang)) {
                    Task { await model.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                }
                if account?.capabilities.markAsDone == true {
                    Button(L10n.t("inbox.mark_done", language: lang)) {
                        Task { await model.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                    }
                }
            }
            if account?.capabilities.unsubscribeThread == true {
                Button(L10n.t("inbox.unsubscribe", language: lang)) {
                    Task { await model.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("\(notification.repoFullName), \(notification.title)")
    }
}
