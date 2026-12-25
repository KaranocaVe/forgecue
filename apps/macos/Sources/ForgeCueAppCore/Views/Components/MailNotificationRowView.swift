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

            VStack(alignment: .leading, spacing: 3) {
                // Line 1: Sender / Context eyebrow (13pt Semibold when unread) + compact timestamp
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(primaryEyebrow(lang: lang))
                        .font(.system(size: 13, weight: notification.unread ? .semibold : .medium))
                        .foregroundStyle(notification.unread ? .primary : .secondary)
                        .lineLimit(1)

                    if store.config.ui.showNumber, let ident = notification.identifier {
                        Text(ident)
                            .font(.system(size: 11.5, design: .monospaced))
                            .foregroundStyle(.secondary)
                            .fixedSize()
                    }

                    Spacer(minLength: 6)

                    Text(PresentationMapping.compactRelativeTime(
                        fromEpochMs: notification.updatedAtEpochMs,
                        language: lang
                    ))
                    .font(.system(size: 11.5).monospacedDigit())
                    .foregroundStyle(.secondary)
                    .fixedSize()
                }

                // Line 2: Calm editorial title (13pt Regular — scannable, never shouting bold)
                Text(PresentationMapping.formattedTitle(
                    notification.title,
                    baseFont: .system(size: 13, weight: .regular),
                    codeFont: .system(size: 12, weight: .regular, design: .monospaced)
                ))
                .foregroundStyle(notification.unread ? .primary : .secondary)
                .lineSpacing(1.5)
                .lineLimit(store.config.ui.wrapNotificationTitle ? nil : 2)
                .multilineTextAlignment(.leading)

                // Line 3: Quiet 12pt metadata & inline micro-signals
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
        .padding(.vertical, 6)
        .alignmentGuide(.listRowSeparatorLeading) { dimensions in
            dimensions[.leading] + 45
        }
        .contentShape(Rectangle())
        .swipeActions(edge: .leading, allowsFullSwipe: true) {
            if notification.unread {
                if account?.capabilities.markAsDone == true {
                    Button {
                        Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Label(L10n.t("action.mark_done", language: lang), systemImage: "checkmark")
                    }
                    .tint(.green)
                }
                Button {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                } label: {
                    Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open.fill")
                }
                .tint(.accentColor)
            }
        }
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            if account?.capabilities.unsubscribeThread == true {
                Button(role: .destructive) {
                    Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                } label: {
                    Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                }
            }
        }
        .contextMenu {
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

            if notification.unread || account?.capabilities.unsubscribeThread == true {
                Divider()
            }

            if notification.unread {
                Button {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                } label: {
                    Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open")
                }

                if account?.capabilities.markAsDone == true {
                    Button {
                        Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Label(L10n.t("action.mark_done", language: lang), systemImage: "checkmark")
                    }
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
        .accessibilityLabel("\(notification.repoFullName), \(notification.title)")
        .accessibilityValue(L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang))
    }

    private func unreadDotColor(isProminent: Bool) -> Color {
        guard notification.unread else { return .clear }
        return isProminent ? .white : .accentColor
    }

    /// Never duplicates repository name when already grouped under a repo section header.
    private func primaryEyebrow(lang: AppLanguage) -> String {
        if showInlineRepo {
            return notification.repoFullName
        }
        if let actor = notification.actorLogin {
            return "@\(actor)"
        }
        return L10n.subjectTypeLabel(notification.subjectType, language: lang)
    }

    @ViewBuilder
    private func metadataRow(lang: AppLanguage, isProminent: Bool) -> some View {
        let showRich = store.config.ui.showPills && store.config.settings.detailedNotifications

        HStack(spacing: 6) {
            if notification.urgency == "urgent" || notification.urgency == "high" {
                let uColor = PresentationMapping.urgencyColor(notification.urgency)
                HStack(spacing: 2) {
                    Image(systemName: PresentationMapping.urgencySymbol(notification.urgency))
                        .font(.system(size: 10, weight: .bold))
                    Text(L10n.urgencyLabel(notification.urgency, language: lang))
                        .font(.caption.weight(.semibold))
                }
                .foregroundStyle(isProminent ? AnyShapeStyle(.primary) : AnyShapeStyle(uColor))
                .fixedSize()
            }

            if showInlineRepo, let actor = notification.actorLogin {
                Text("@\(actor)")
                    .lineLimit(1)
                Text("·")
                    .opacity(0.6)
            }

            Text(L10n.reasonTitle(notification.reason, language: lang))
                .lineLimit(1)

            if showRich {
                if let checkStatus = notification.checksStatus, notification.checksTotal > 0 {
                    let (sym, color): (String, Color) = switch checkStatus {
                    case "success": ("checkmark.circle.fill", .green)
                    case "failure": ("xmark.circle.fill", .red)
                    default: ("clock.fill", .orange)
                    }
                    HStack(spacing: 2.5) {
                        Image(systemName: sym)
                            .foregroundStyle(isProminent ? AnyShapeStyle(.primary) : AnyShapeStyle(color))
                        Text("\(notification.checksPassed)/\(notification.checksTotal)")
                            .monospacedDigit()
                    }
                }

                if let decision = notification.reviewDecision {
                    let (sym, color, key): (String, Color, String) = switch decision {
                    case "approved": ("checkmark.seal.fill", .green, "review.approved")
                    case "changes_requested": ("exclamationmark.bubble.fill", .red, "review.changes_requested")
                    default: ("eye.fill", .orange, "review.review_required")
                    }
                    Image(systemName: sym)
                        .foregroundStyle(isProminent ? AnyShapeStyle(.primary) : AnyShapeStyle(color))
                        .accessibilityLabel(L10n.t(key, language: lang))
                }

                if let comments = notification.commentCount, comments > 0 {
                    HStack(spacing: 2.5) {
                        Image(systemName: "bubble.right")
                        Text("\(comments)")
                            .monospacedDigit()
                    }
                }

                if let milestone = notification.milestoneTitle {
                    HStack(spacing: 2.5) {
                        Image(systemName: "signpost.right")
                        Text(milestone)
                            .lineLimit(1)
                    }
                }
            }
        }
        .font(.callout)
        .foregroundStyle(.secondary)
    }
}
