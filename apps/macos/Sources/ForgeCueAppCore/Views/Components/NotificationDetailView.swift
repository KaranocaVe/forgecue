import ForgeCueFFI
import SwiftUI

/// Native macOS Inspector / Detail view displayed in the trailing column of the Main Window.
///
/// Honors `buttons.md › Style` (exactly ONE prominent primary action: "Open in Browser"),
/// `typography.md` (macOS built-in text styles), and `layout.md` (aligned, grouped progressive disclosure).
public struct NotificationDetailView: View {
    let store: AppStore
    let notification: FfiNotification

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
                // Header: Repository + Subject type/state badge + Title
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 8) {
                        Image(systemName: PresentationMapping.subjectSymbol(
                            subjectType: notification.subjectType,
                            state: notification.state
                        ))
                        .font(.title3.weight(.semibold))
                        .foregroundStyle(PresentationMapping.subjectColor(
                            subjectType: notification.subjectType,
                            state: notification.state,
                            monochrome: monochrome
                        ))

                        Text(notification.repoFullName)
                            .font(.callout.weight(.medium))
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)

                        if let ident = notification.identifier {
                            Text(ident)
                                .font(.callout.monospacedDigit())
                                .foregroundStyle(.tertiary)
                        }

                        Spacer()

                        if let st = notification.state {
                            Text(L10n.stateLabel(st, language: lang))
                                .font(.caption.weight(.medium))
                                .padding(.horizontal, 8)
                                .padding(.vertical, 3)
                                .background(
                                    Color(nsColor: .quaternaryLabelColor).opacity(0.32),
                                    in: Capsule()
                                )
                        }
                    }

                    Text(PresentationMapping.formattedTitle(notification.title, baseFont: .title2.weight(.semibold)))
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)

                    HStack(spacing: 6) {
                        if let actor = notification.actorLogin {
                            Label("@\(actor)", systemImage: notification.actorIsBot ? "cpu" : "person")
                                .font(.callout)
                                .foregroundStyle(.secondary)
                            Text("·")
                                .foregroundStyle(.tertiary)
                        }
                        Text(L10n.reasonTitle(notification.reason, language: lang))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                        let rel = PresentationMapping.relativeTime(fromIso: notification.updatedAtIso, language: lang)
                        if !rel.isEmpty {
                            Text("·")
                                .foregroundStyle(.tertiary)
                            Text(rel)
                                .font(.callout)
                                .foregroundStyle(.secondary)
                        }
                    }
                }

                // Action Bar: ONE prominent primary CTA + non-truncating secondary controls (`buttons.md › Style`)
                HStack(spacing: 8) {
                    Button {
                        Task { await store.openNotification(accountId: notification.accountId, notificationId: notification.id) }
                    } label: {
                        Label(L10n.t("action.open_in_browser", language: lang), systemImage: "safari")
                    }
                    .buttonStyle(.borderedProminent)
                    .fixedSize()

                    if notification.unread {
                        if account?.capabilities.markAsDone == true {
                            Button {
                                Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                            } label: {
                                Label(L10n.t("action.done", language: lang), systemImage: "checkmark.circle")
                            }
                            .fixedSize()
                            .help(L10n.t("action.mark_done", language: lang))
                        }

                        Button {
                            Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                        } label: {
                            Label(L10n.t("action.read", language: lang), systemImage: "checkmark")
                        }
                        .fixedSize()
                        .help(L10n.t("action.mark_read", language: lang))
                    }

                    if account?.capabilities.unsubscribeThread == true {
                        Button {
                            Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                        } label: {
                            Image(systemName: "bell.slash")
                                .frame(minWidth: 20, minHeight: 16)
                        }
                        .help(L10n.t("action.unsubscribe", language: lang))
                        .accessibilityLabel(L10n.t("action.unsubscribe", language: lang))
                    }

                    Spacer(minLength: 4)

                    Button {
                        Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
                    } label: {
                        Image(systemName: "doc.on.doc")
                            .frame(minWidth: 20, minHeight: 16)
                    }
                    .help(L10n.t("action.copy_link", language: lang))
                    .accessibilityLabel(L10n.t("action.copy_link", language: lang))
                }

                if let failure {
                    HStack(spacing: 8) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundStyle(.red)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(L10n.errorTitle(failure.error.kind, language: lang))
                                .font(.callout.weight(.semibold))
                            Text(L10n.errorDescription(failure.error.kind, language: lang))
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                    }
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.red.opacity(0.08), in: RoundedRectangle(cornerRadius: 8, style: .continuous))
                }

                Divider()

                // Structured Details Grid
                VStack(alignment: .leading, spacing: 14) {
                    detailSection(title: L10n.t("detail.overview", language: lang)) {
                        LabeledContent(L10n.t("detail.type", language: lang)) {
                            Text(L10n.subjectTypeLabel(notification.subjectType, language: lang))
                        }
                        if let account {
                            LabeledContent(L10n.t("detail.account", language: lang)) {
                                Text("@\(account.login) (\(account.hostname))")
                            }
                        }
                        if let milestone = notification.milestoneTitle {
                            LabeledContent(L10n.t("detail.milestone", language: lang)) {
                                Text(milestone)
                            }
                        }
                        if let issueType = notification.issueTypeName {
                            LabeledContent(L10n.t("detail.issue_type", language: lang)) {
                                Text(issueType)
                            }
                        }
                        if let issueStatus = notification.issueStatusName {
                            LabeledContent(L10n.t("detail.issue_status", language: lang)) {
                                Text(issueStatus)
                            }
                        }
                        if let total = notification.subIssuesTotal, total > 0 {
                            let done = notification.subIssuesCompleted ?? 0
                            LabeledContent(L10n.t("detail.sub_issues", language: lang)) {
                                Text("\(done) / \(total)")
                                    .monospacedDigit()
                            }
                        }
                        if notification.isStacked,
                           let pos = notification.stackPosition,
                           let depth = notification.stackDepth
                        {
                            LabeledContent(L10n.t("detail.pr_stack", language: lang)) {
                                Text("\(pos) / \(depth)")
                                    .monospacedDigit()
                            }
                        }
                        if let comments = notification.commentCount, comments > 0 {
                            LabeledContent(L10n.t("detail.comments", language: lang)) {
                                Text("\(comments)")
                                    .monospacedDigit()
                            }
                        }
                    }

                    if notification.checksTotal > 0 {
                        detailSection(title: L10n.t("detail.checks", language: lang)) {
                            VStack(alignment: .leading, spacing: 6) {
                                ProgressView(
                                    value: Double(notification.checksPassed),
                                    total: Double(max(1, notification.checksTotal))
                                )
                                HStack {
                                    Text(L10n.f(
                                        "detail.checks_summary",
                                        language: lang,
                                        Int(notification.checksPassed),
                                        Int(notification.checksTotal)
                                    ))
                                    .font(.subheadline.monospacedDigit())
                                    .foregroundStyle(.secondary)
                                    if notification.checksFailed > 0 {
                                        Text("·")
                                            .foregroundStyle(.tertiary)
                                        Text(L10n.f("detail.checks_failed", language: lang, Int(notification.checksFailed)))
                                            .font(.subheadline.monospacedDigit())
                                            .foregroundStyle(.red)
                                    }
                                }
                            }
                        }
                    }

                    if notification.reviewDecision != nil || !notification.reviewers.isEmpty {
                        detailSection(title: L10n.t("detail.reviews", language: lang)) {
                            if let decision = notification.reviewDecision {
                                LabeledContent(L10n.t("detail.review_decision", language: lang)) {
                                    Text(L10n.t("review.\(decision)", language: lang))
                                }
                            }
                            ForEach(Array(notification.reviewers.enumerated()), id: \.offset) { _, reviewer in
                                LabeledContent("@\(reviewer.user)") {
                                    HStack(spacing: 6) {
                                        if let state = reviewer.state {
                                            Text(state.replacingOccurrences(of: "_", with: " ").capitalized)
                                                .foregroundStyle(.secondary)
                                        }
                                        if reviewer.totalThreads > 0 {
                                            Text("\(reviewer.resolvedThreads)/\(reviewer.totalThreads)")
                                                .font(.caption.monospacedDigit())
                                                .foregroundStyle(.tertiary)
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if !notification.labels.isEmpty || !notification.issueFields.isEmpty {
                        detailSection(title: L10n.t("detail.labels", language: lang)) {
                            if !notification.labels.isEmpty {
                                LazyVGrid(
                                    columns: [GridItem(.adaptive(minimum: 90), spacing: 6, alignment: .leading)],
                                    alignment: .leading,
                                    spacing: 6
                                ) {
                                    ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                                        HStack(spacing: 5) {
                                            Circle()
                                                .fill(PresentationMapping.labelSwatchColor(label.colorHex))
                                                .frame(width: 8, height: 8)
                                            Text(label.name)
                                                .font(.callout)
                                                .lineLimit(1)
                                        }
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 3)
                                        .background(Color(nsColor: .controlBackgroundColor), in: Capsule())
                                        .overlay(Capsule().strokeBorder(Color(nsColor: .separatorColor), lineWidth: 0.5))
                                    }
                                }
                            }
                            ForEach(Array(notification.issueFields.enumerated()), id: \.offset) { _, field in
                                LabeledContent(field.name) {
                                    Text(field.value)
                                }
                            }
                        }
                    }

                    if !notification.reactions.isEmpty {
                        detailSection(title: L10n.t("detail.reactions", language: lang)) {
                            HStack(spacing: 8) {
                                ForEach(Array(notification.reactions.enumerated()), id: \.offset) { _, rx in
                                    Text("\(PresentationMapping.reactionEmoji(for: rx.content)) \(rx.count)")
                                        .font(.callout.monospacedDigit())
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 4)
                                        .background(Color(nsColor: .controlBackgroundColor), in: Capsule())
                                        .overlay(Capsule().strokeBorder(Color(nsColor: .separatorColor), lineWidth: 0.5))
                                }
                            }
                        }
                    }
                }
            }
            .padding(20)
        }
        .background(Color(nsColor: .textBackgroundColor))
    }

    private func detailSection<Content: View>(
        title: String,
        @ViewBuilder content: () -> Content
    ) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title)
                .font(.headline)
                .foregroundStyle(.primary)
            VStack(alignment: .leading, spacing: 8) {
                content()
            }
            .labeledContentStyle(InspectorLabeledContentStyle())
            .font(.callout)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct InspectorLabeledContentStyle: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            configuration.label
                .foregroundStyle(.secondary)
                .frame(width: 108, alignment: .trailing)
            configuration.content
                .foregroundStyle(.primary)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}
