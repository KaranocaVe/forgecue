import ForgeCueFFI
import SwiftUI

/// Authentic Apple Mail-caliber row for the 3-column Main Window list.
///
/// Uses `@Environment(\.backgroundProminence)` instead of manual `isSelected` color
/// overrides so focused blue selection adapts cleanly to white while unfocused grey
/// selection retains full semantic vibrancy (`focus-and-selection.md`).
public struct MailNotificationRowView: View {
    let store: AppStore
    let notification: FfiNotification
    let account: FfiAccount?
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool

    @Environment(\.backgroundProminence) private var backgroundProminence

    public init(
        store: AppStore,
        notification: FfiNotification,
        account: FfiAccount?,
        actionFailure: FfiActionFailure?,
        showInlineRepo: Bool
    ) {
        self.store = store
        self.notification = notification
        self.account = account
        self.actionFailure = actionFailure
        self.showInlineRepo = showInlineRepo
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let monochrome = !store.config.ui.showStatusIconColors
        let isProminent = (backgroundProminence == .increased)

        HStack(alignment: .top, spacing: 9) {
            // Leading unread dot + calibrated semantic status badge
            HStack(spacing: 5) {
                Circle()
                    .fill(unreadDotColor(isProminent: isProminent))
                    .frame(width: 7, height: 7)
                    .accessibilityHidden(true)

                SubjectIconBadge(
                    subjectType: notification.subjectType,
                    state: notification.state,
                    unread: notification.unread,
                    monochrome: monochrome,
                    size: 24
                )
                .accessibilityLabel(L10n.subjectTypeLabel(notification.subjectType, language: lang))
            }
            .padding(.top, 2)

            VStack(alignment: .leading, spacing: 3.5) {
                // Line 1: Notification Title (primary focal anchor) + compact relative timestamp.
                // Never spams bold "Check Suite" on CI rows when actorLogin is nil.
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(PresentationMapping.formattedTitle(
                        notification.title,
                        baseFont: .system(size: 13, weight: notification.unread ? .semibold : .regular),
                        codeFont: .system(size: 11.5, weight: notification.unread ? .semibold : .regular, design: .monospaced)
                    ))
                    .foregroundStyle(notification.unread ? .primary : .secondary)
                    .lineSpacing(1.5)
                    .lineLimit(store.config.ui.wrapNotificationTitle ? nil : 2)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)

                    Text(PresentationMapping.compactRelativeTime(
                        fromEpochMs: notification.updatedAtEpochMs,
                        language: lang
                    ))
                    .font(.system(size: 11.5).monospacedDigit())
                    .foregroundStyle(.secondary)
                    .fixedSize()
                }

                // Line 2: Calm structured metadata (repo/actor, #number, reason, CI & review signals)
                metadataRow(lang: lang, isProminent: isProminent)

                if let failure = actionFailure {
                    Label(
                        L10n.errorDescription(failure.error.kind, language: lang),
                        systemImage: "exclamationmark.circle.fill"
                    )
                    .font(.caption)
                    .foregroundStyle(isProminent ? AnyShapeStyle(.primary) : AnyShapeStyle(.red))
                    .padding(.top, 1)
                }
            }
        }
        .padding(.horizontal, 4)
        .padding(.vertical, 7)
        .alignmentGuide(.listRowSeparatorLeading) { dimensions in
            // 4pt horizontal pad + 7pt dot + 5pt gap + 24pt badge + 9pt gap = 49pt
            dimensions[.leading] + 49
        }
        .contentShape(Rectangle())
        .swipeActions(edge: .leading, allowsFullSwipe: !PresentationMapping.isDestructiveDone(account)) {
            let destructive = PresentationMapping.isDestructiveDone(account)
            if !destructive && PresentationMapping.canMarkAsDone(notification, account: account) {
                Button {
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
                }
                .tint(.green)
            }
            if notification.unread {
                Button {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                } label: {
                    Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open.fill")
                }
                .tint(.accentColor)
            }
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            if PresentationMapping.isDestructiveDone(account) {
                Button(role: .destructive) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title
                    )
                } label: {
                    Label(
                        L10n.doneActionLabel(doneSemantics: account?.capabilities.doneSemantics, language: lang),
                        systemImage: "trash"
                    )
                }
            }
            if account?.capabilities.unsubscribeThread == true {
                Button(role: .destructive) {
                    Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                } label: {
                    Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                }
            }
        }
        .contextMenu {
            let canDone = PresentationMapping.canMarkAsDone(notification, account: account)
            let isDestructive = PresentationMapping.isDestructiveDone(account)

            Button {
                Task { await store.openNotification(accountId: notification.accountId, notificationId: notification.id) }
            } label: {
                Label(L10n.t("action.open_in_browser", language: lang), systemImage: "arrow.up.right.square")
            }

            Button {
                Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
            } label: {
                Label(L10n.t("action.copy_link", language: lang), systemImage: "link")
            }

            if notification.unread || canDone || account?.capabilities.unsubscribeThread == true {
                Divider()
            }

            if notification.unread {
                Button {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                } label: {
                    Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open")
                }
            }

            if canDone {
                Button(role: isDestructive ? .destructive : nil) {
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
                }
            }

            if account?.capabilities.unsubscribeThread == true {
                Button {
                    Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                } label: {
                    Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                }
            }

            if account?.capabilities.remoteResolve == true {
                Divider()
                Button {
                    Task { await store.resolveNotifications(accountId: notification.accountId, ids: [notification.id]) }
                } label: {
                    Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
                }
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(PresentationMapping.displayContainerName(notification.repoFullName)), \(notification.title)")
        .accessibilityValue(L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang))
    }

    private func unreadDotColor(isProminent: Bool) -> Color {
        guard notification.unread else { return .clear }
        return isProminent ? .white : .accentColor
    }

    @ViewBuilder
    private func metadataRow(lang: AppLanguage, isProminent: Bool) -> some View {
        let showRich = store.config.ui.showPills && (store.config.settings.detailedNotifications || notification.enriched)

        HStack(alignment: .center, spacing: 5) {
            if notification.urgency == "urgent" || notification.urgency == "high" {
                let uColor = PresentationMapping.urgencyColor(notification.urgency)
                Text(L10n.urgencyLabel(notification.urgency, language: lang))
                    .font(.system(size: 10.5, weight: .semibold))
                    .foregroundStyle(isProminent ? Color.white : uColor)
                    .padding(.horizontal, 5.5)
                    .padding(.vertical, 1)
                    .background(
                        (isProminent ? Color.white.opacity(0.22) : uColor.opacity(0.14)),
                        in: Capsule()
                    )
                    .fixedSize()
                Text("·")
                    .opacity(0.55)
            }

            if showInlineRepo {
                Text(notification.repoName)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Text("·")
                    .opacity(0.55)
            }

            if store.config.ui.showNumber, let ident = notification.identifier {
                Text(ident)
                    .monospacedDigit()
                    .fixedSize()
                Text("·")
                    .opacity(0.55)
            }

            if let actor = notification.actorLogin {
                Text("@\(actor)")
                    .lineLimit(1)
                    .truncationMode(.tail)
            } else {
                Text(L10n.subjectTypeLabel(notification.subjectType, language: lang))
                    .lineLimit(1)
            }

            Text("·")
                .opacity(0.55)

            Text(L10n.reasonTitle(notification.reason, language: lang))
                .lineLimit(1)
                .layoutPriority(1)

            if showRich {
                if let checkStatus = notification.checksStatus, notification.checksTotal > 0 {
                    let (sym, color): (String, Color) = switch checkStatus {
                    case "success": ("checkmark.circle.fill", .green)
                    case "failure": ("xmark.circle.fill", .red)
                    default: ("clock.fill", .orange)
                    }
                    Text("·")
                        .opacity(0.55)
                    HStack(spacing: 2.5) {
                        Image(systemName: sym)
                            .font(.system(size: 11))
                            .foregroundStyle(isProminent ? AnyShapeStyle(.primary) : AnyShapeStyle(color))
                        Text("\(notification.checksPassed)/\(notification.checksTotal)")
                            .monospacedDigit()
                    }
                    .fixedSize()
                }

                if let decision = notification.reviewDecision {
                    let (sym, color, key): (String, Color, String) = switch decision {
                    case "approved": ("checkmark.seal.fill", .green, "review.approved")
                    case "changes_requested": ("exclamationmark.bubble.fill", .red, "review.changes_requested")
                    default: ("eye.fill", .orange, "review.review_required")
                    }
                    Text("·")
                        .opacity(0.55)
                    Image(systemName: sym)
                        .font(.system(size: 11))
                        .foregroundStyle(isProminent ? AnyShapeStyle(.primary) : AnyShapeStyle(color))
                        .accessibilityLabel(L10n.t(key, language: lang))
                }

                if let comments = notification.commentCount, comments > 0 {
                    Text("·")
                        .opacity(0.55)
                    HStack(spacing: 2.5) {
                        Image(systemName: "bubble.right")
                            .font(.system(size: 10.5))
                        Text("\(comments)")
                            .monospacedDigit()
                    }
                    .fixedSize()
                }
            }
        }
        .font(.callout)
        .foregroundStyle(.secondary)
    }
}
