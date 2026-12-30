import ForgeCueFFI
import SwiftUI

/// Native Apple Passwords + System Settings Detail Reader for Column 3 of the Main Window.
///
/// Dynamic HIG invariants:
/// - Resets scroll position cleanly when switching notifications (`.id(notification.compositeKey)` on `ScrollView`).
/// - Semantic typography (`.title2.monospaced()` inline code) & live relative timestamp updates (`store.relativeClockDate`).
/// - Full `ShareLink`, VoiceOver headings (`.isHeader`), hidden decorative symbols/dots, and descriptive pill labels.
public struct NotificationDetailView: View {
    let store: AppStore
    let notification: FfiNotification

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.undoManager) private var undoManager

    public init(store: AppStore, notification: FfiNotification) {
        self.store = store
        self.notification = notification
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let account = store.account(for: notification.accountId)
        let failure = store.actionFailure(for: notification.compositeKey)
        let monochrome = !store.config.ui.showStatusIconColors

        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                heroSummaryCard(account: account, monochrome: monochrome, lang: lang)

                Divider()

                if let excerpt = notification.excerpt?.trimmingCharacters(in: .whitespacesAndNewlines),
                   !excerpt.isEmpty
                {
                    detailCardContainer(title: L10n.t("detail.summary", language: lang)) {
                        Text(PresentationMapping.formattedTitle(
                            excerpt,
                            baseFont: .body,
                            codeFont: .body.monospaced()
                        ))
                        .foregroundStyle(.primary)
                        .lineSpacing(3)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 12)
                    }
                }

                if let failure {
                    NativeStatusBanner(
                        symbolName: "exclamationmark.triangle.fill",
                        tint: .red,
                        title: L10n.errorTitle(failure.error.kind, language: lang),
                        subtitle: L10n.errorDescription(failure.error.kind, language: lang)
                    )
                }

                if notification.checksTotal > 0 {
                    checksBanner(lang: lang)
                }

                if shouldShowReviewBanner {
                    reviewBanner(lang: lang)
                }

                informationCard(account: account, lang: lang)

                if !notification.reviewers.isEmpty {
                    reviewersCard(lang: lang)
                }

                if !notification.labels.isEmpty {
                    labelsCard(lang: lang)
                }

                if !notification.reactions.isEmpty {
                    reactionsCard(lang: lang)
                }
            }
            .frame(maxWidth: 640, alignment: .leading)
            .padding(.horizontal, 26)
            .padding(.vertical, 22)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        // Reset vertical scroll offset cleanly whenever the selected notification changes (`scroll-views.md`).
        .id(notification.compositeKey)
        .background(Color(nsColor: .textBackgroundColor))
        .forgeCueScrollEdge(.top, soft: true)
    }

    // MARK: - Left-Aligned Apple Editorial Reading Header

    private func heroSummaryCard(
        account: FfiAccount?,
        monochrome: Bool,
        lang: AppLanguage
    ) -> some View {
        let tint = PresentationMapping.subjectColor(
            subjectType: notification.subjectType,
            state: notification.state,
            monochrome: monochrome || !notification.unread
        )
        let symbol = PresentationMapping.subjectSymbol(
            subjectType: notification.subjectType,
            state: notification.state
        )
        let isMuted = monochrome || !notification.unread
        let badgeForeground: Color = isMuted
            ? .secondary
            : (colorScheme == .light ? tint.mix(with: .black, by: 0.14) : tint.mix(with: .white, by: 0.24))

        let stateText: String? = notification.state.flatMap { $0.isEmpty ? nil : L10n.stateLabel($0, language: lang) }
        let kindLabel = L10n.subjectTypeLabel(notification.subjectType, language: lang)
        let actorDisplay: String = {
            if let name = notification.actorName?.trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty {
                return name
            }
            if let label = notification.displayActorLabel?.trimmingCharacters(in: .whitespacesAndNewlines), !label.isEmpty {
                return label
            }
            return notification.repoOwnerLogin
        }()
        let avatarFallbackSymbol: String? = {
            if notification.actorIsBot { return "cpu.fill" }
            if notification.actorLogin == nil && PresentationMapping.isIpOrHostAddress(notification.repoOwnerLogin) {
                return PresentationMapping.forgeSymbol(notification.forge)
            }
            return nil
        }()

        return VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .center, spacing: 8) {
                HStack(spacing: 5) {
                    Image(systemName: symbol)
                        .font(.caption.weight(.semibold))
                        .accessibilityHidden(true)
                    Text(stateText ?? kindLabel)
                        .font(.caption.weight(.semibold))
                        .lineLimit(1)
                }
                .foregroundStyle(badgeForeground)
                .padding(.horizontal, 8.5)
                .padding(.vertical, 3)
                .background(
                    (isMuted ? Color.primary : tint).opacity(colorScheme == .dark ? 0.18 : 0.11),
                    in: Capsule()
                )
                .fixedSize()

                if let ident = notification.identifier, !ident.isEmpty {
                    Text(stateText != nil ? "\(kindLabel) \(ident)" : ident)
                        .font(.callout.weight(.medium).monospacedDigit())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }

                if notification.urgency == "urgent" || notification.urgency == "high" {
                    urgencyBadge(lang: lang)
                        .fixedSize()
                }

                Spacer(minLength: 8)

                Text(PresentationMapping.compactRelativeTime(
                    fromEpochMs: notification.updatedAtEpochMs,
                    language: lang,
                    now: store.relativeClockDate
                ))
                .font(.callout.monospacedDigit())
                .foregroundStyle(.tertiary)
                .fixedSize()
                .accessibilityLabel(PresentationMapping.relativeTime(fromEpochMs: notification.updatedAtEpochMs, language: lang))
            }

            Text(PresentationMapping.formattedTitle(
                notification.title,
                baseFont: .title2.weight(.bold),
                codeFont: .title3.weight(.semibold).monospaced()
            ))
            .foregroundStyle(.primary)
            .multilineTextAlignment(.leading)
            .lineSpacing(2)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityAddTraits(.isHeader)

            HStack(spacing: 6) {
                CircularAvatarView(
                    urlString: notification.actorAvatarUrl ?? notification.repoOwnerAvatarUrl,
                    seed: notification.actorLogin ?? notification.repoOwnerLogin,
                    fallbackSymbol: avatarFallbackSymbol,
                    size: 20
                )

                Text(actorDisplay)
                    .fontWeight(.medium)
                    .foregroundStyle(.primary)
                    .lineLimit(1)
                    .truncationMode(.tail)

                Text("·")
                    .foregroundStyle(.tertiary)
                    .accessibilityHidden(true)

                Text(PresentationMapping.displayContainerName(for: notification))
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .textSelection(.enabled)
            }
            .font(.callout)
            .foregroundStyle(.secondary)

            heroActionPills(account: account, lang: lang)
                .padding(.top, 2)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func heroActionPills(account: FfiAccount?, lang: AppLanguage) -> some View {
        let isDestructive = PresentationMapping.isDestructiveDone(account)
        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)
        let isInFlight = store.inFlightNotificationKeys.contains(notification.compositeKey)

        return FlowLayout(spacing: 8, lineSpacing: 8) {
            AppleCapsuleActionButton(prominent: true, isDisabled: isInFlight) {
                Task {
                    await store.openNotification(
                        accountId: notification.accountId,
                        notificationId: notification.id
                    )
                }
            } label: {
                Label(L10n.t("action.open_in_browser", language: lang), systemImage: "arrow.up.right.square")
                    .lineLimit(1)
            }

            if !isDestructive && canDone {
                AppleCapsuleActionButton(prominent: false, isDisabled: isInFlight) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title,
                        host: .mainWindow,
                        undoManager: undoManager
                    )
                } label: {
                    Label(
                        L10n.doneActionLabel(capabilities: account?.capabilities, language: lang),
                        systemImage: L10n.doneActionSymbol(capabilities: account?.capabilities)
                    )
                    .lineLimit(1)
                }
                .help(L10n.doneActionTooltip(capabilities: account?.capabilities, language: lang))
            }

            if notification.unread {
                AppleCapsuleActionButton(prominent: false, isDisabled: isInFlight) {
                    Task {
                        await store.markAsRead(
                            accountId: notification.accountId,
                            ids: [notification.id]
                        )
                    }
                } label: {
                    Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open")
                        .lineLimit(1)
                }
                .help(L10n.t("tooltip.mark_read", language: lang))
            }

            if isDestructive && canDone {
                AppleCapsuleActionButton(prominent: false, destructive: true, isDisabled: isInFlight) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title,
                        host: .mainWindow,
                        undoManager: undoManager
                    )
                } label: {
                    Label(
                        L10n.doneActionLabel(capabilities: account?.capabilities, short: true, language: lang),
                        systemImage: L10n.doneActionSymbol(capabilities: account?.capabilities)
                    )
                    .lineLimit(1)
                }
                .help(L10n.t("tooltip.delete_remote", language: lang))
            }

            if account?.capabilities.remoteResolve == true {
                AppleCapsuleActionButton(prominent: false, isDisabled: isInFlight) {
                    store.requestResolveNotifications([notification], undoManager: undoManager)
                } label: {
                    Label(L10n.t("action.resolve_remote_short", language: lang), systemImage: "checkmark.shield")
                        .lineLimit(1)
                }
                .help(L10n.t("tooltip.resolve_remote", language: lang))
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func urgencyBadge(lang: AppLanguage) -> some View {
        let tint = PresentationMapping.urgencyColor(notification.urgency)
        let fg: Color = colorScheme == .light
            ? tint.mix(with: .black, by: 0.14)
            : tint.mix(with: .white, by: 0.28)

        return HStack(spacing: 4) {
            Image(systemName: PresentationMapping.urgencySymbol(notification.urgency))
                .font(.caption2.weight(.bold))
                .accessibilityHidden(true)
            Text(L10n.urgencyLabel(notification.urgency, language: lang))
                .font(.caption.weight(.semibold))
        }
        .foregroundStyle(contrast == .increased ? Color.primary : fg)
        .padding(.horizontal, 8)
        .padding(.vertical, 2.5)
        .background(tint.opacity(colorScheme == .dark ? 0.22 : 0.13), in: Capsule())
        .overlay {
            if colorScheme == .dark {
                Capsule().strokeBorder(tint.opacity(0.35), lineWidth: 0.5)
            }
        }
    }

    // MARK: - Contextual Status Banners

    private func checksBanner(lang: AppLanguage) -> some View {
        let (color, symbol, title): (Color, String, String) = {
            if notification.checksFailed > 0 {
                return (.red, "xmark.circle.fill", L10n.f("detail.checks_failed", language: lang, Int(notification.checksFailed)))
            } else if notification.checksStatus == "failure" {
                return (.red, "xmark.circle.fill", L10n.t("detail.checks_failed_generic", language: lang))
            } else if notification.checksStatus == "success" || notification.checksPassed == notification.checksTotal {
                return (.green, "checkmark.circle.fill", L10n.t("detail.checks_passed", language: lang))
            } else {
                return (.orange, "clock.fill", L10n.t("detail.checks_running", language: lang))
            }
        }()

        let subtitle = L10n.f(
            "detail.checks_summary",
            language: lang,
            Int(notification.checksPassed),
            Int(notification.checksTotal)
        )

        let total = max(1, Int(notification.checksTotal))
        let passed = min(total, Int(notification.checksPassed))
        let rawFailed = min(total - passed, Int(notification.checksFailed))
        let failed = (rawFailed == 0 && notification.checksStatus == "failure" && passed < total)
            ? (total - passed)
            : rawFailed
        let pending = max(0, total - passed - failed)
        let isRunning = pending > 0 && failed == 0 && notification.checksStatus != "failure"
        let completedSegments = (passed > 0 ? 1 : 0) + (failed > 0 ? 1 : 0)

        return NativeStatusBanner(
            symbolName: symbol,
            tint: color,
            title: title,
            subtitle: subtitle
        ) {
            HStack(spacing: 6) {
                if isRunning {
                    ProgressView()
                        .controlSize(.mini)
                }
                Text("\(notification.checksPassed)/\(notification.checksTotal)")
                    .font(.body.weight(.semibold).monospacedDigit())
                    .foregroundStyle(colorScheme == .light ? color.mix(with: .black, by: 0.12) : color)
                    .accessibilityLabel(subtitle)
            }
        } bottom: {
            GeometryReader { geo in
                let gap: CGFloat = completedSegments > 1 ? 1.5 : 0
                let usableWidth = max(0, geo.size.width - gap * CGFloat(max(0, completedSegments - 1)))
                ZStack(alignment: .leading) {
                    Capsule()
                        .fill(
                            isRunning
                                ? Color.orange.opacity(colorScheme == .dark ? 0.22 : 0.16)
                                : Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10)
                        )
                    if passed > 0 || failed > 0 {
                        HStack(spacing: gap) {
                            if passed > 0 {
                                Rectangle()
                                    .fill(Color.green)
                                    .frame(width: usableWidth * CGFloat(passed) / CGFloat(total))
                            }
                            if failed > 0 {
                                Rectangle()
                                    .fill(Color.red)
                                    .frame(width: usableWidth * CGFloat(failed) / CGFloat(total))
                            }
                        }
                        .clipShape(Capsule())
                    }
                }
            }
            .frame(height: 5)
            .accessibilityElement()
            .accessibilityLabel(title)
            .accessibilityValue(subtitle)
        }
    }

    private var shouldShowReviewBanner: Bool {
        notification.reviewDecision != nil
    }

    private func reviewBanner(lang: AppLanguage) -> some View {
        let (color, symbol, title, subtitle): (Color, String, String, String) = {
            switch notification.reviewDecision {
            case "approved":
                return (
                    .green,
                    "checkmark.seal.fill",
                    L10n.t("review.approved", language: lang),
                    L10n.t("detail.review_approved_banner", language: lang)
                )
            case "changes_requested":
                return (
                    .red,
                    "exclamationmark.bubble.fill",
                    L10n.t("review.changes_requested", language: lang),
                    L10n.t("detail.review_changes_banner", language: lang)
                )
            default:
                let reasonSubtitleKey: String = switch notification.reason {
                case "approval_requested": "detail.review_approval_banner"
                case "attention_requested": "detail.review_attention_banner"
                default: "detail.review_needed_banner"
                }
                return (
                    .orange,
                    "eye.fill",
                    L10n.reasonTitle(notification.reason, language: lang),
                    L10n.t(reasonSubtitleKey, language: lang)
                )
            }
        }()

        return NativeStatusBanner(
            symbolName: symbol,
            tint: color,
            title: title,
            subtitle: subtitle
        )
    }

    // MARK: - Apple Passwords / System Settings Borderless Grouped Cards

    private func detailCardContainer<Content: View>(
        title: String?,
        @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            if let title {
                Text(title)
                    .font(.callout.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 6)
                    .accessibilityAddTraits(.isHeader)
            }

            AppleDetailGroupSurface(cornerRadius: 14) {
                content()
            }
        }
    }

    private func informationCard(account: FfiAccount?, lang: AppLanguage) -> some View {
        var rows: [(String, String)] = [
            (L10n.containerKindLabel(notification.containerKind, language: lang), PresentationMapping.displayContainerName(for: notification)),
            (L10n.t("detail.reason", language: lang), L10n.reasonTitle(notification.reason, language: lang)),
            (
                L10n.t("detail.updated", language: lang),
                PresentationMapping.formattedDateTime(fromEpochMs: notification.updatedAtEpochMs, language: lang)
            ),
        ]
        if notification.urgency != "normal" {
            rows.append((L10n.t("detail.urgency", language: lang), L10n.urgencyLabel(notification.urgency, language: lang)))
        }
        if let account {
            rows.append((
                L10n.t("detail.account", language: lang),
                "\(PresentationMapping.displayAccountHandle(account)) · \(PresentationMapping.displayHost(account.hostname, forge: account.forge))"
            ))
        }
        if let milestone = notification.milestoneTitle {
            rows.append((L10n.t("detail.milestone", language: lang), milestone))
        }
        if let issueType = notification.issueTypeName {
            rows.append((L10n.t("detail.issue_type", language: lang), issueType))
        }
        let canonicalStatuses: Set<String> = [
            "backlog", "todo", "in_progress", "inprogress", "in_review", "inreview",
            "done", "not_planned", "notplanned", "duplicate",
        ]
        if let kind = notification.issueStatusKind?.lowercased(), canonicalStatuses.contains(kind) {
            rows.append((L10n.t("detail.issue_status", language: lang), L10n.issueStatusLabel(kind, language: lang)))
        } else if let issueStatus = notification.issueStatusName, !issueStatus.isEmpty {
            rows.append((L10n.t("detail.issue_status", language: lang), issueStatus))
        } else if let kind = notification.issueStatusKind, !kind.isEmpty {
            rows.append((L10n.t("detail.issue_status", language: lang), L10n.issueStatusLabel(kind, language: lang)))
        }
        if let total = notification.subIssuesTotal, total > 0 {
            let done = notification.subIssuesCompleted ?? 0
            rows.append((L10n.t("detail.sub_issues", language: lang), "\(done) / \(total)"))
        }
        if notification.isStacked,
           let pos = notification.stackPosition,
           let depth = notification.stackDepth
        {
            rows.append((L10n.t("detail.pr_stack", language: lang), "\(pos) / \(depth)"))
        }
        if let comments = notification.commentCount, comments > 0 {
            rows.append((L10n.t("detail.comments", language: lang), "\(comments)"))
        }
        let trimmedExcerpt = notification.excerpt?.trimmingCharacters(in: .whitespacesAndNewlines)
        for field in notification.issueFields {
            let trimmedVal = field.value.trimmingCharacters(in: .whitespacesAndNewlines)
            if let trimmedExcerpt, !trimmedExcerpt.isEmpty, trimmedVal == trimmedExcerpt {
                continue
            }
            rows.append((
                L10n.issueFieldLabel(field.name, language: lang),
                L10n.issueFieldValue(name: field.name, value: field.value, language: lang)
            ))
        }

        return detailCardContainer(title: L10n.t("detail.information", language: lang)) {
            VStack(spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.offset) { idx, row in
                    HStack(alignment: .firstTextBaseline, spacing: 16) {
                        Text(row.0)
                            .font(.body)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: true, vertical: false)

                        Spacer(minLength: 16)

                        Text(row.1)
                            .font(.body.monospacedDigit())
                            .foregroundStyle(.primary)
                            .multilineTextAlignment(.trailing)
                            .fixedSize(horizontal: false, vertical: true)
                            .layoutPriority(1)
                            .textSelection(.enabled)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 9)

                    if idx < rows.count - 1 {
                        Divider()
                            .padding(.leading, 14)
                    }
                }
            }
        }
    }

    private func reviewersCard(lang: AppLanguage) -> some View {
        detailCardContainer(title: L10n.t("detail.reviews", language: lang)) {
            VStack(spacing: 0) {
                ForEach(Array(notification.reviewers.enumerated()), id: \.offset) { idx, reviewer in
                    HStack(spacing: 10) {
                        CircularAvatarView(urlString: nil, seed: reviewer.user, size: 26)
                        Text("@\(reviewer.user)")
                            .font(.body.weight(.medium))
                            .foregroundStyle(.primary)

                        Spacer()

                        if let state = reviewer.state {
                            Text(L10n.reviewStateLabel(state, language: lang))
                                .font(.callout.weight(.medium))
                                .foregroundStyle(reviewerStateColor(state))
                        }

                        if reviewer.totalThreads > 0 {
                            Text("\(reviewer.resolvedThreads)/\(reviewer.totalThreads)")
                                .font(.callout.monospacedDigit())
                                .foregroundStyle(.secondary)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(
                                    Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.07),
                                    in: Capsule()
                                )
                                .accessibilityLabel(
                                    L10n.f(
                                        "a11y.resolved_threads",
                                        language: lang,
                                        Int(reviewer.resolvedThreads),
                                        Int(reviewer.totalThreads)
                                    )
                                )
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)

                    if idx < notification.reviewers.count - 1 {
                        Divider()
                            .padding(.leading, 50)
                    }
                }
            }
        }
    }

    private func reviewerStateColor(_ state: String) -> Color {
        switch state.lowercased() {
        case "approved": return .green
        case "changes_requested": return .red
        default: return .secondary
        }
    }

    private func labelsCard(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        return detailCardContainer(title: L10n.t("detail.labels", language: lang)) {
            FlowLayout(spacing: 7, lineSpacing: 7) {
                ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                    HStack(spacing: 5) {
                        Circle()
                            .fill(PresentationMapping.labelSwatchColor(label.colorHex, colorScheme: colorScheme))
                            .overlay(
                                Circle().strokeBorder(
                                    colorScheme == .dark ? Color.white.opacity(0.35) : Color.primary.opacity(0.14),
                                    lineWidth: 0.5
                                )
                            )
                            .frame(width: 8, height: 8)
                            .accessibilityHidden(true)
                        Text(label.name)
                            .font(.callout.weight(.medium))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(
                        Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.06),
                        in: Capsule()
                    )
                    .overlay {
                        if increased {
                            Capsule().strokeBorder(Color.primary.opacity(0.32), lineWidth: 1)
                        } else if colorScheme == .dark {
                            Capsule().strokeBorder(Color.white.opacity(0.10), lineWidth: 0.5)
                        }
                    }
                }
            }
            .padding(14)
        }
    }

    private func reactionsCard(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        return detailCardContainer(title: L10n.t("detail.reactions", language: lang)) {
            FlowLayout(spacing: 7, lineSpacing: 7) {
                ForEach(Array(notification.reactions.enumerated()), id: \.offset) { _, rx in
                    Text("\(rx.emoji) \(rx.count)")
                        .font(.callout.monospacedDigit())
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(
                            Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.06),
                            in: Capsule()
                        )
                        .overlay {
                            if increased {
                                Capsule().strokeBorder(Color.primary.opacity(0.32), lineWidth: 1)
                            } else if colorScheme == .dark {
                                Capsule().strokeBorder(Color.white.opacity(0.10), lineWidth: 0.5)
                            }
                        }
                        .accessibilityLabel("\(rx.content), \(rx.count)")
                }
            }
            .padding(14)
        }
    }
}

/// Apple Mail-style Column 3 multi-selection summary when 2+ notifications are selected.
public struct MultiSelectionDetailView: View {
    let store: AppStore
    let items: [FfiNotification]
    @Environment(\.undoManager) private var undoManager

    public init(store: AppStore, items: [FfiNotification]) {
        self.store = store
        self.items = items
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let unreadCount = items.filter(\.unread).count
        let safeDoneItems = items.filter {
            let acct = store.account(for: $0.accountId)
            return PresentationMapping.canMarkAsDone($0, account: acct) && !PresentationMapping.isDestructiveDone(acct)
        }
        let destructiveItems = items.filter {
            let acct = store.account(for: $0.accountId)
            return PresentationMapping.canMarkAsDone($0, account: acct) && PresentationMapping.isDestructiveDone(acct)
        }
        let safeBatch = L10n.batchDonePresentation(
            items: safeDoneItems,
            accountFor: store.account(for:),
            language: lang
        )
        let destructiveBatch = L10n.batchDonePresentation(
            items: destructiveItems,
            accountFor: store.account(for:),
            language: lang
        )
        let canUnsubCount = items.filter {
            store.account(for: $0.accountId)?.capabilities.unsubscribeThread == true
        }.count

        ContentUnavailableView {
            Label(
                L10n.plural("detail.multi_selection.title", count: items.count, language: lang),
                systemImage: "bell.badge"
            )
        } description: {
            Text(
                unreadCount > 0
                    ? L10n.plural("detail.multi_selection.unread_subtitle", count: unreadCount, language: lang)
                    : L10n.t("detail.multi_selection.all_read_subtitle", language: lang)
            )
        } actions: {
            FlowLayout(spacing: 8, lineSpacing: 8, alignment: .center) {
                if !safeDoneItems.isEmpty {
                    AppleCapsuleActionButton(prominent: true) {
                        store.requestMarkNotificationsAsDone(safeDoneItems, host: .mainWindow, undoManager: undoManager)
                    } label: {
                        Label(safeBatch.label, systemImage: safeBatch.symbolName)
                    }
                    .help(safeBatch.tooltip)
                }
                if unreadCount > 0 {
                    AppleCapsuleActionButton(prominent: safeDoneItems.isEmpty) {
                        store.markNotificationsAsRead(items)
                    } label: {
                        Label(
                            L10n.plural("action.mark_read_count", count: unreadCount, language: lang),
                            systemImage: "envelope.open"
                        )
                    }
                    .help(L10n.t("tooltip.mark_read", language: lang))
                }
                AppleCapsuleActionButton(prominent: false) {
                    store.copyShareableLinks(items)
                } label: {
                    Label(L10n.t("action.copy_links", language: lang), systemImage: "link")
                }
                .help(L10n.t("tooltip.copy_link", language: lang))
                if !destructiveItems.isEmpty {
                    AppleCapsuleActionButton(prominent: false, destructive: true) {
                        store.requestMarkNotificationsAsDone(destructiveItems, host: .mainWindow, undoManager: undoManager)
                    } label: {
                        Label(destructiveBatch.label, systemImage: destructiveBatch.symbolName)
                    }
                    .help(destructiveBatch.tooltip)
                }
                if canUnsubCount > 0 {
                    AppleCapsuleActionButton(prominent: false, destructive: true) {
                        store.requestUnsubscribeNotifications(items, undoManager: undoManager)
                    } label: {
                        Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                    }
                    .help(L10n.t("tooltip.unsubscribe", language: lang))
                }
            }
            .frame(maxWidth: 420)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(nsColor: .textBackgroundColor))
    }
}
