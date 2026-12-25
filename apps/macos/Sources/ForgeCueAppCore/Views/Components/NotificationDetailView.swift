import ForgeCueFFI
import SwiftUI

/// Native Apple Mail + Contacts / Finder Get Info style Detail Reader for Column 3.
///
/// Design invariants:
/// - Pure calm macOS canvas (`Color(nsColor: .textBackgroundColor)`), zero decorative gradient washes.
/// - Apple Mail message-header rhythm (status pill + identifier + timestamp, `Title 2` bold subject,
///   actor row, crisp hairline `Divider()`).
/// - Apple aligned-spine grouped inspector table (`112pt` right-aligned labels + `14pt` gutter +
///   left-aligned values) inside a single calm grouped inset card — eliminating both the 400pt
///   white-river gap and non-Apple Bento dashboard tiles.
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
                // 1. Apple Mail Message Header: Status Eyebrow + Title + Actor
                VStack(alignment: .leading, spacing: 14) {
                    HStack(spacing: 8) {
                        subjectStateBadge(monochrome: monochrome, lang: lang)

                        if let ident = notification.identifier {
                            Text(ident)
                                .font(.callout.monospacedDigit())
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

                    Text(PresentationMapping.formattedTitle(
                        notification.title,
                        baseFont: .title2.weight(.bold),
                        codeFont: .system(size: 16, weight: .semibold, design: .monospaced)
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

                Divider()

                // 2. Contextual Status Sections (Error / CI Checks / PR Review)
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

                // 3. Apple Aligned-Spine Grouped Inspector Information Table
                informationCard(account: account, lang: lang)

                // 4. Reviewers Card
                if !notification.reviewers.isEmpty {
                    reviewersCard(lang: lang)
                }

                // 5. Labels & Reactions Cards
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

        let ratio = min(1.0, max(0.0, Double(notification.checksPassed) / Double(max(1, notification.checksTotal))))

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
                ZStack(alignment: .leading) {
                    Capsule()
                        .fill(Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10))
                    Capsule()
                        .fill(color)
                        .frame(width: max(ratio > 0 ? 5 : 0, geo.size.width * ratio))
                }
            }
            .frame(height: 5)
            .accessibilityElement()
            .accessibilityLabel(title)
            .accessibilityValue(subtitle)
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
            (L10n.t("detail.repository", language: lang), notification.repoFullName),
            (L10n.t("detail.type", language: lang), L10n.subjectTypeLabel(notification.subjectType, language: lang)),
        ]
        if let state = notification.state, !state.isEmpty {
            rows.append((L10n.t("detail.state", language: lang), L10n.stateLabel(state, language: lang)))
        }
        rows.append((L10n.t("detail.reason", language: lang), L10n.reasonTitle(notification.reason, language: lang)))
        rows.append((
            L10n.t("detail.updated", language: lang),
            PresentationMapping.formattedDateTime(fromEpochMs: notification.updatedAtEpochMs, language: lang)
        ))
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
                    HStack(alignment: .firstTextBaseline, spacing: 14) {
                        Text(row.0)
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .frame(width: 112, alignment: .trailing)

                        Text(row.1)
                            .font(.body.monospacedDigit())
                            .foregroundStyle(.primary)
                            .multilineTextAlignment(.leading)
                            .lineLimit(2)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .textSelection(.enabled)
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 9)

                    if idx < rows.count - 1 {
                        Divider()
                            .padding(.leading, 140)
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
