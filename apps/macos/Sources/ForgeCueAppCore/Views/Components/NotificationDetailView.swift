import ForgeCueFFI
import SwiftUI

/// Native Apple Passwords + System Settings Detail Reader for Column 3 of the Main Window.
///
/// Modeled directly on macOS 26/27 Apple Passwords (`passwords_2.png`) and System Settings (`settings_0.png`):
/// - Pure calm macOS canvas (`Color(nsColor: .textBackgroundColor)`), zero decorative gradient washes.
/// - Centered Apple Passwords Hero Summary Card (`16pt` borderless soft surface) featuring a `48pt`
///   solid Apple rounded-square status badge, bold subject title, state & identifier subtitle,
///   actor/repository context, and native capsule action pills — ensuring even brief CI alerts feel
///   balanced and immediately actionable without a barren bottom void.
/// - Borderless soft grouped surfaces (`AppleDetailGroupSurface`, `14pt` corners) for contextual
///   status banners, Passwords-style `Information` rows, Reviewers, Labels, and Reactions.
public struct NotificationDetailView: View {
    let store: AppStore
    let notification: FfiNotification

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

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
                // 1. Calm Left-Aligned Editorial Document Header (zero centered sticker box)
                heroSummaryCard(account: account, monochrome: monochrome, lang: lang)

                Divider()

                // 2. Excerpt Summary (Sentry culprits, Gotify/ntfy bodies, Gerrit reasons, Feed summaries)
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

                // 3. Contextual Status Cards (Error / CI Checks / PR Review Decision)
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

                // 4. Structured Thread Context Card
                informationCard(account: account, lang: lang)

                // 5. Reviewers Card
                if !notification.reviewers.isEmpty {
                    reviewersCard(lang: lang)
                }

                // 6. Labels & Reactions Cards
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
        .background(Color(nsColor: .textBackgroundColor))
        .forgeCueScrollEdge(.top)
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
            if let login = notification.actorLogin?.trimmingCharacters(in: .whitespacesAndNewlines), !login.isEmpty {
                return PresentationMapping.displayActorHandle(login, forge: notification.forge)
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
            // Eyebrow row: compact semantic state pill + subject identifier + relative timestamp
            HStack(alignment: .center, spacing: 8) {
                HStack(spacing: 5) {
                    Image(systemName: symbol)
                        .font(.system(size: 11, weight: .semibold))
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
                    language: lang
                ))
                .font(.callout.monospacedDigit())
                .foregroundStyle(.tertiary)
                .fixedSize()
            }

            // Left-aligned bold subject title
            Text(PresentationMapping.formattedTitle(
                notification.title,
                baseFont: .title2.weight(.bold),
                codeFont: .system(size: 16, weight: .semibold, design: .monospaced)
            ))
            .foregroundStyle(.primary)
            .multilineTextAlignment(.leading)
            .lineSpacing(2)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)

            // Compact author + repository bar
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

                Text(PresentationMapping.displayContainerName(notification.repoFullName))
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .textSelection(.enabled)
            }
            .font(.callout)
            .foregroundStyle(.secondary)

            // Left-aligned wrapping action strip so localized multi-button rows never clip or push columns
            heroActionPills(account: account, lang: lang)
                .padding(.top, 2)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func heroActionPills(account: FfiAccount?, lang: AppLanguage) -> some View {
        let isDestructive = PresentationMapping.isDestructiveDone(account)
        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)

        return FlowLayout(spacing: 8, lineSpacing: 8) {
            AppleCapsuleActionButton(prominent: true) {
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
                AppleCapsuleActionButton(prominent: false) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title
                    )
                } label: {
                    Label(
                        L10n.doneActionLabel(doneSemantics: account?.capabilities.doneSemantics, language: lang),
                        systemImage: L10n.doneActionSymbol(doneSemantics: account?.capabilities.doneSemantics)
                    )
                    .lineLimit(1)
                }
            } else if notification.unread {
                AppleCapsuleActionButton(prominent: false) {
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
            }

            if isDestructive {
                AppleCapsuleActionButton(prominent: false, destructive: true) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title
                    )
                } label: {
                    Label(
                        L10n.doneActionLabel(doneSemantics: "delete_remote", short: true, language: lang),
                        systemImage: "trash"
                    )
                    .lineLimit(1)
                }
                .help(L10n.doneActionLabel(doneSemantics: "delete_remote", language: lang))
            }

            if account?.capabilities.remoteResolve == true {
                AppleCapsuleActionButton(prominent: false) {
                    Task {
                        await store.resolveNotifications(
                            accountId: notification.accountId,
                            ids: [notification.id]
                        )
                    }
                } label: {
                    Label(L10n.t("action.resolve_remote_short", language: lang), systemImage: "checkmark.shield")
                        .lineLimit(1)
                }
                .help(L10n.t("action.resolve_remote", language: lang))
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
                .font(.system(size: 10, weight: .bold))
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
        let activeSegments = (passed > 0 ? 1 : 0) + (failed > 0 ? 1 : 0) + (pending > 0 ? 1 : 0)

        return NativeStatusBanner(
            symbolName: symbol,
            tint: color,
            title: title,
            subtitle: subtitle
        ) {
            Text("\(notification.checksPassed)/\(notification.checksTotal)")
                .font(.body.weight(.semibold).monospacedDigit())
                .foregroundStyle(colorScheme == .light ? color.mix(with: .black, by: 0.12) : color)
        } bottom: {
            GeometryReader { geo in
                let gap: CGFloat = activeSegments > 1 ? 1.5 : 0
                let usableWidth = max(0, geo.size.width - gap * CGFloat(max(0, activeSegments - 1)))
                ZStack(alignment: .leading) {
                    Capsule()
                        .fill(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10))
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
                        if pending > 0 {
                            Rectangle()
                                .fill(Color.orange)
                                .frame(width: usableWidth * CGFloat(pending) / CGFloat(total))
                        }
                    }
                    .clipShape(Capsule())
                }
            }
            .frame(height: 5)
            .accessibilityElement()
            .accessibilityLabel(title)
            .accessibilityValue(subtitle)
        }
    }

    private var shouldShowReviewBanner: Bool {
        // Only render a dedicated review banner when an explicit review decision exists
        // (Approved / Changes requested); plain "Review requested" is already surfaced in Details.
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
            }

            AppleDetailGroupSurface(cornerRadius: 14) {
                content()
            }
        }
    }

    private func informationCard(account: FfiAccount?, lang: AppLanguage) -> some View {
        var rows: [(String, String)] = [
            (L10n.containerKindLabel(notification.containerKind, language: lang), PresentationMapping.displayContainerName(notification.repoFullName)),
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
                            .lineLimit(2)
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
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 10)

                    if idx < notification.reviewers.count - 1 {
                        Divider()
                            .padding(.leading, 52)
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
            .padding(16)
        }
    }

    private func reactionsCard(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        return detailCardContainer(title: L10n.t("detail.reactions", language: lang)) {
            FlowLayout(spacing: 7, lineSpacing: 7) {
                ForEach(Array(notification.reactions.enumerated()), id: \.offset) { _, rx in
                    Text("\(PresentationMapping.reactionEmoji(for: rx.content)) \(rx.count)")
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
                }
            }
            .padding(16)
        }
    }
}
