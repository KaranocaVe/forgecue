import ForgeCueFFI
import SwiftUI

/// Apple Mail + Finder Inspector Detail Reader for the trailing column of the Main Window.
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
                // 1. Subtle Mail Eyebrow Row
                HStack(alignment: .center) {
                    HStack(spacing: 6) {
                        Image(systemName: PresentationMapping.subjectSymbol(
                            subjectType: notification.subjectType,
                            state: notification.state
                        ))
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(PresentationMapping.subjectColor(
                            subjectType: notification.subjectType,
                            state: notification.state,
                            monochrome: monochrome
                        ))

                        Text(L10n.subjectTypeLabel(notification.subjectType, language: lang))
                            .font(.subheadline.weight(.medium))
                            .foregroundStyle(.secondary)

                        if let ident = notification.identifier {
                            Text(ident)
                                .font(.subheadline.monospacedDigit())
                                .foregroundStyle(.tertiary)
                        }
                    }

                    Spacer()

                    Button {
                        Task {
                            await store.openNotification(
                                accountId: notification.accountId,
                                notificationId: notification.id
                            )
                        }
                    } label: {
                        HStack(spacing: 4) {
                            Text(L10n.t("detail.open_web_short", language: lang))
                            Image(systemName: "arrow.up.right")
                                .font(.caption.weight(.semibold))
                        }
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(Color.accentColor)
                    }
                    .buttonStyle(.plain)
                }

                // 2. Mail Message Header (Circular Avatar + Title + Repo/Actor + Timestamp/State)
                HStack(alignment: .top, spacing: 14) {
                    CircularAvatarView(
                        urlString: notification.actorAvatarUrl ?? notification.repoOwnerAvatarUrl,
                        seed: notification.actorLogin ?? notification.repoOwnerLogin,
                        fallbackSymbol: notification.actorIsBot ? "cpu.fill" : nil,
                        size: 42
                    )

                    VStack(alignment: .leading, spacing: 4) {
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            Text(notification.actorName ?? notification.actorLogin.map { "@\($0)" } ?? notification.repoOwnerLogin)
                                .font(.headline)
                                .foregroundStyle(.primary)

                            Spacer(minLength: 8)

                            Text(PresentationMapping.formattedDateTime(fromEpochMs: notification.updatedAtEpochMs, language: lang))
                                .font(.subheadline.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }

                        Text(PresentationMapping.formattedTitle(
                            notification.title,
                            baseFont: .title3.weight(.semibold),
                            codeFont: .title3.weight(.semibold).monospaced()
                        ))
                        .foregroundStyle(.primary)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 1)

                        HStack(spacing: 6) {
                            Text(notification.repoFullName)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .textSelection(.enabled)

                            Text("·")
                                .foregroundStyle(.tertiary)

                            Text(L10n.reasonTitle(notification.reason, language: lang))
                                .font(.subheadline)
                                .foregroundStyle(.secondary)

                            Spacer(minLength: 8)

                            if let st = notification.state {
                                statePill(state: st, monochrome: monochrome, lang: lang)
                            }
                        }
                        .padding(.top, 2)
                    }
                }

                Divider()

                // 3. Contextual Left-Accent-Bar Callout Cards
                if let failure {
                    AccentBarCalloutCard(
                        accentColor: .red,
                        symbolName: "exclamationmark.triangle.fill",
                        title: L10n.errorTitle(failure.error.kind, language: lang),
                        subtitle: L10n.errorDescription(failure.error.kind, language: lang)
                    )
                }

                if notification.checksTotal > 0 {
                    checksCalloutCard(lang: lang)
                }

                if shouldShowReviewBanner {
                    reviewCalloutCard(lang: lang)
                }

                // 4. Finder Preview-Style Information Table
                informationSection(account: account, lang: lang)

                // 5. Reviewers
                if !notification.reviewers.isEmpty {
                    reviewersSection(lang: lang)
                }

                // 6. Labels
                if !notification.labels.isEmpty {
                    labelsSection(lang: lang)
                }

                // 7. Reactions
                if !notification.reactions.isEmpty {
                    reactionsSection(lang: lang)
                }
            }
            .padding(.horizontal, 26)
            .padding(.vertical, 22)
        }
        .background(Color(nsColor: .textBackgroundColor))
    }

    // MARK: - Subsections

    private func statePill(state: String, monochrome: Bool, lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        let color = PresentationMapping.subjectColor(
            subjectType: notification.subjectType,
            state: state,
            monochrome: monochrome
        )
        let fg: Color = monochrome
            ? (increased ? .primary : .secondary)
            : (increased ? .primary : color.mix(with: colorScheme == .light ? .black : .white, by: 0.16))
        return Text(L10n.stateLabel(state, language: lang))
            .font(.caption.weight(.semibold))
            .foregroundStyle(fg)
            .padding(.horizontal, 9)
            .padding(.vertical, 3)
            .background(
                (monochrome ? Color.secondary : color).opacity(colorScheme == .dark ? 0.22 : 0.14),
                in: Capsule()
            )
            .overlay(
                Capsule()
                    .strokeBorder(
                        increased ? (monochrome ? Color.primary : color).opacity(0.6) : Color.clear,
                        lineWidth: increased ? 1 : 0
                    )
            )
    }

    private func checksCalloutCard(lang: AppLanguage) -> some View {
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

        return AccentBarCalloutCard(
            accentColor: color,
            symbolName: symbol,
            title: title,
            subtitle: subtitle
        ) {
            Text("\(notification.checksPassed)/\(notification.checksTotal)")
                .font(.subheadline.weight(.semibold).monospacedDigit())
                .foregroundStyle(color)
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

    private func reviewCalloutCard(lang: AppLanguage) -> some View {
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

        return AccentBarCalloutCard(
            accentColor: color,
            symbolName: symbol,
            title: title,
            subtitle: subtitle
        ) {
            Button(L10n.t("action.open", language: lang)) {
                Task {
                    await store.openNotification(
                        accountId: notification.accountId,
                        notificationId: notification.id
                    )
                }
            }
            .controlSize(.small)
        }
    }

    private func informationSection(account: FfiAccount?, lang: AppLanguage) -> some View {
        var rows: [(String, String)] = [
            (L10n.t("detail.type", language: lang), L10n.subjectTypeLabel(notification.subjectType, language: lang)),
        ]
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

        return VStack(alignment: .leading, spacing: 10) {
            Text(L10n.t("detail.information", language: lang))
                .font(.headline)
                .foregroundStyle(.primary)

            VStack(spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.offset) { idx, row in
                    HStack(alignment: .firstTextBaseline, spacing: 16) {
                        Text(row.0)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                        Spacer(minLength: 12)
                        Text(row.1)
                            .font(.subheadline.monospacedDigit())
                            .foregroundStyle(.primary)
                            .multilineTextAlignment(.trailing)
                            .textSelection(.enabled)
                    }
                    .padding(.vertical, 7)

                    if idx < rows.count - 1 {
                        Divider()
                    }
                }
            }
        }
    }

    private func reviewersSection(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(L10n.t("detail.reviews", language: lang))
                .font(.headline)
                .foregroundStyle(.primary)

            VStack(spacing: 0) {
                ForEach(Array(notification.reviewers.enumerated()), id: \.offset) { idx, reviewer in
                    HStack(spacing: 10) {
                        CircularAvatarView(
                            urlString: nil,
                            seed: reviewer.user,
                            size: 24
                        )
                        Text("@\(reviewer.user)")
                            .font(.subheadline.weight(.medium))
                            .foregroundStyle(.primary)

                        Spacer()

                        if let state = reviewer.state {
                            Text(L10n.reviewStateLabel(state, language: lang))
                                .font(.subheadline)
                                .foregroundStyle(reviewerStateColor(state))
                        }

                        if reviewer.totalThreads > 0 {
                            Text("\(reviewer.resolvedThreads)/\(reviewer.totalThreads)")
                                .font(.caption.monospacedDigit())
                                .foregroundStyle(.secondary)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(Color.primary.opacity(0.06), in: Capsule())
                        }
                    }
                    .padding(.vertical, 7)

                    if idx < notification.reviewers.count - 1 {
                        Divider()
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

    private func labelsSection(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        return VStack(alignment: .leading, spacing: 10) {
            Text(L10n.t("detail.labels", language: lang))
                .font(.headline)
                .foregroundStyle(.primary)

            FlowLayout(spacing: 6, lineSpacing: 6) {
                ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                    HStack(spacing: 5) {
                        Circle()
                            .fill(PresentationMapping.labelSwatchColor(label.colorHex))
                            .frame(width: 8, height: 8)
                        Text(label.name)
                            .font(.subheadline)
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 9)
                    .padding(.vertical, 4)
                    .background(
                        Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.045),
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
        }
    }

    private func reactionsSection(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        return VStack(alignment: .leading, spacing: 10) {
            Text(L10n.t("detail.reactions", language: lang))
                .font(.headline)
                .foregroundStyle(.primary)

            FlowLayout(spacing: 6, lineSpacing: 6) {
                ForEach(Array(notification.reactions.enumerated()), id: \.offset) { _, rx in
                    Text("\(PresentationMapping.reactionEmoji(for: rx.content)) \(rx.count)")
                        .font(.subheadline.monospacedDigit())
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(
                            Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.045),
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
        }
    }
}
