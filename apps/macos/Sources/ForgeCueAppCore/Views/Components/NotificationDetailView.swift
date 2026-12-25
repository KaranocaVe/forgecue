import ForgeCueFFI
import SwiftUI

/// Editorial Detail Reader for Column 3 of the Main Window.
///
/// Design invariants:
/// - Constrained `680pt` reading column centered on a calm macOS canvas (eliminates 500pt voids).
/// - Standard macOS typography scale (`17pt .title2` title, `13pt .body` metadata, `12pt .callout` secondary).
/// - Grouped native macOS cards (`Color(nsColor: .controlBackgroundColor)`) instead of Notion left-bar boxes.
/// - Zero duplicate "Open in Browser" chrome (canonical Open action lives in the window toolbar).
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
            VStack(alignment: .leading, spacing: 20) {
                // 1. Subject Type + State Eyebrow Pill, Urgency Pill & Identifier
                HStack(spacing: 8) {
                    subjectStateBadge(monochrome: monochrome, lang: lang)

                    if notification.urgency == "urgent" || notification.urgency == "high" {
                        urgencyBadge(lang: lang)
                    }

                    if let ident = notification.identifier {
                        Text(ident)
                            .font(.callout.monospaced())
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)
                    }

                    Spacer()

                    Text(PresentationMapping.formattedDateTime(
                        fromEpochMs: notification.updatedAtEpochMs,
                        language: lang
                    ))
                    .font(.callout.monospacedDigit())
                    .foregroundStyle(.secondary)
                }

                // 2. Editorial Title (17pt .title2) + Actor / Repository Header
                VStack(alignment: .leading, spacing: 14) {
                    Text(PresentationMapping.formattedTitle(
                        notification.title,
                        baseFont: .title2.weight(.semibold),
                        codeFont: .system(size: 15.5, weight: .semibold, design: .monospaced)
                    ))
                    .foregroundStyle(.primary)
                    .lineSpacing(2)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)

                    HStack(spacing: 12) {
                        CircularAvatarView(
                            urlString: notification.actorAvatarUrl ?? notification.repoOwnerAvatarUrl,
                            seed: notification.actorLogin ?? notification.repoOwnerLogin,
                            fallbackSymbol: notification.actorIsBot ? "cpu.fill" : nil,
                            size: 38
                        )

                        VStack(alignment: .leading, spacing: 2) {
                            Text(notification.actorName
                                ?? notification.actorLogin.map { "@\($0)" }
                                ?? notification.repoOwnerLogin)
                                .font(.body.weight(.semibold))
                                .foregroundStyle(.primary)

                            HStack(spacing: 6) {
                                Text(notification.repoFullName)
                                    .textSelection(.enabled)
                                Text("·")
                                    .foregroundStyle(.tertiary)
                                Text(L10n.reasonTitle(notification.reason, language: lang))
                            }
                            .font(.callout)
                            .foregroundStyle(.secondary)
                        }
                    }
                }

                // 3. Excerpt Summary (Sentry culprits, Gotify/ntfy bodies, Gerrit reasons, Feed summaries)
                if let excerpt = notification.excerpt?.trimmingCharacters(in: .whitespacesAndNewlines),
                   !excerpt.isEmpty
                {
                    detailCardContainer(title: L10n.t("detail.summary", language: lang)) {
                        Text(excerpt)
                            .font(.body)
                            .foregroundStyle(.primary)
                            .lineSpacing(3)
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(14)
                    }
                }

                // 4. Native Grouped Contextual Status Banners (Error / CI Checks / PR Review)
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

                if account?.capabilities.remoteResolve == true {
                    HStack {
                        Button {
                            Task { await store.resolveNotifications(accountId: notification.accountId, ids: [notification.id]) }
                        } label: {
                            Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
                        }
                        .controlSize(.regular)
                        Spacer()
                    }
                }

                // 5. Compact Grouped Information Card (13pt body typography)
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
            .frame(maxWidth: 680, alignment: .leading)
            .padding(.horizontal, 28)
            .padding(.vertical, 24)
            .frame(maxWidth: .infinity, alignment: .center)
        }
        .background(Color(nsColor: .textBackgroundColor))
        .forgeCueScrollEdge(.top)
    }

    // MARK: - Eyebrow Subject/State Pill

    private func subjectStateBadge(monochrome: Bool, lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        let tint = PresentationMapping.subjectColor(
            subjectType: notification.subjectType,
            state: notification.state,
            monochrome: monochrome
        )
        let fg: Color = monochrome
            ? .secondary
            : (colorScheme == .light ? tint.mix(with: .black, by: 0.14) : tint)

        let typeLabel = L10n.subjectTypeLabel(notification.subjectType, language: lang)
        let combinedLabel: String = {
            if let st = notification.state, !st.isEmpty {
                return "\(typeLabel) · \(L10n.stateLabel(st, language: lang))"
            }
            return typeLabel
        }()

        return HStack(spacing: 5) {
            Image(systemName: PresentationMapping.subjectSymbol(
                subjectType: notification.subjectType,
                state: notification.state
            ))
            .font(.system(size: 11.5, weight: .semibold))
            Text(combinedLabel)
                .font(.callout.weight(.semibold))
        }
        .foregroundStyle(increased ? Color.primary : fg)
        .padding(.horizontal, 10)
        .padding(.vertical, 4)
        .background(
            (monochrome ? Color.secondary : tint).opacity(colorScheme == .dark ? 0.18 : 0.12),
            in: Capsule()
        )
        .overlay(
            Capsule()
                .strokeBorder(
                    increased ? (monochrome ? Color.primary : tint).opacity(0.6) : Color.clear,
                    lineWidth: increased ? 1 : 0
                )
        )
    }

    private func urgencyBadge(lang: AppLanguage) -> some View {
        let tint = PresentationMapping.urgencyColor(notification.urgency)
        let fg: Color = colorScheme == .light ? tint.mix(with: .black, by: 0.14) : tint

        return HStack(spacing: 4) {
            Image(systemName: PresentationMapping.urgencySymbol(notification.urgency))
                .font(.system(size: 10.5, weight: .bold))
            Text(L10n.urgencyLabel(notification.urgency, language: lang))
                .font(.callout.weight(.semibold))
        }
        .foregroundStyle(contrast == .increased ? Color.primary : fg)
        .padding(.horizontal, 9)
        .padding(.vertical, 4)
        .background(tint.opacity(colorScheme == .dark ? 0.20 : 0.12), in: Capsule())
    }

    // MARK: - Native Status Banners

    private func checksBanner(lang: AppLanguage) -> some View {
        let (color, symbol, title): (Color, String, String) = {
            if notification.checksFailed > 0 || notification.checksStatus == "failure" {
                return (.red, "xmark.circle.fill", L10n.f("detail.checks_failed", language: lang, Int(notification.checksFailed)))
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
            ProgressView(
                value: Double(notification.checksPassed),
                total: Double(max(1, notification.checksTotal))
            )
            .tint(color)
        }
    }

    private var shouldShowReviewBanner: Bool {
        if notification.reviewDecision != nil {
            return true
        }
        guard notification.reason == "review_requested" || notification.reason == "approval_requested" else {
            return false
        }
        let st = notification.state?.lowercased()
        return st == nil || st == "open" || st == "draft" || st == "reopened"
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
                return (
                    .orange,
                    "eye.fill",
                    L10n.reasonTitle("review_requested", language: lang),
                    L10n.t("detail.review_needed_banner", language: lang)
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

    // MARK: - Grouped Information, Reviewers, Labels & Reactions Cards

    private func detailCardContainer<Content: View>(
        title: String,
        @ViewBuilder content: () -> Content
    ) -> some View {
        let increased = (contrast == .increased)
        let shape = RoundedRectangle(cornerRadius: 12, style: .continuous)

        return VStack(alignment: .leading, spacing: 8) {
            Text(title)
                .font(.callout.weight(.semibold))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 4)

            content()
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color(nsColor: .controlBackgroundColor), in: shape)
                .overlay(
                    shape.strokeBorder(
                        Color.primary.opacity(increased ? 0.30 : (colorScheme == .dark ? 0.10 : 0.075)),
                        lineWidth: increased ? 1 : 0.5
                    )
                )
        }
    }

    private func informationCard(account: FfiAccount?, lang: AppLanguage) -> some View {
        var rows: [(String, String)] = [
            (L10n.t("detail.type", language: lang), L10n.subjectTypeLabel(notification.subjectType, language: lang)),
        ]
        if notification.urgency != "normal" {
            rows.append((L10n.t("detail.urgency", language: lang), L10n.urgencyLabel(notification.urgency, language: lang)))
        }
        if let account {
            rows.append((L10n.t("detail.account", language: lang), "@\(account.login) · \(PresentationMapping.displayHost(account.hostname))"))
        }
        if let milestone = notification.milestoneTitle {
            rows.append((L10n.t("detail.milestone", language: lang), milestone))
        }
        if let issueType = notification.issueTypeName {
            rows.append((L10n.t("detail.issue_type", language: lang), issueType))
        }
        if let issueStatus = notification.issueStatusName {
            rows.append((L10n.t("detail.issue_status", language: lang), issueStatus))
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
        for field in notification.issueFields {
            rows.append((field.name, field.value))
        }

        return detailCardContainer(title: L10n.t("detail.information", language: lang)) {
            VStack(spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.offset) { idx, row in
                    HStack(alignment: .firstTextBaseline, spacing: 16) {
                        Text(row.0)
                            .font(.body)
                            .foregroundStyle(.secondary)
                        Spacer(minLength: 16)
                        Text(row.1)
                            .font(.body.monospacedDigit())
                            .foregroundStyle(.primary)
                            .multilineTextAlignment(.trailing)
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
                                .background(Color.primary.opacity(0.06), in: Capsule())
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 9)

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
                            .fill(PresentationMapping.labelSwatchColor(label.colorHex))
                            .frame(width: 8, height: 8)
                        Text(label.name)
                            .font(.callout)
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(
                        Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.05),
                        in: Capsule()
                    )
                    .overlay(
                        Capsule()
                            .strokeBorder(
                                Color.primary.opacity(increased ? 0.30 : (colorScheme == .dark ? 0.12 : 0.08)),
                                lineWidth: increased ? 1 : 0.5
                            )
                    )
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
                    Text("\(PresentationMapping.reactionEmoji(for: rx.content)) \(rx.count)")
                        .font(.callout.monospacedDigit())
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(
                            Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.05),
                            in: Capsule()
                        )
                        .overlay(
                            Capsule()
                                .strokeBorder(
                                    Color.primary.opacity(increased ? 0.30 : (colorScheme == .dark ? 0.12 : 0.08)),
                                    lineWidth: increased ? 1 : 0.5
                                )
                        )
                }
            }
            .padding(14)
        }
    }
}
