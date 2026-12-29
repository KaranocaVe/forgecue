import AppKit
import ForgeCueFFI
import SwiftUI

/// Authentic Apple Mail-caliber row for the 3-column Main Window list.
///
/// Dynamic HIG invariants:
/// - Apple Mail swipe convention: leading full-swipe marks Read; trailing swipes Mark Done / Unsubscribe.
/// - Semantic typography (`.body`, `.subheadline`, `.callout`) so Dynamic Type scales cleanly without inverting hierarchy.
/// - Single composed VoiceOver element with named `.accessibilityAction(named:)` entries (zero `"middle dot"` stops).
/// - Deterministic, zero-thrash layout during Split View resize, plus `.draggable` and `.copyable` support.
public struct MailNotificationRowView: View {
    let store: AppStore
    let notification: FfiNotification
    let account: FfiAccount?
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool

    @Environment(\.undoManager) private var undoManager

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
        let wrapTitle = store.config.ui.wrapNotificationTitle
        let showRich = store.config.ui.showPills && (store.config.settings.detailedNotifications || notification.enriched)
        let showNumber = store.config.ui.showNumber
        let isInFlight = store.inFlightNotificationKeys.contains(notification.compositeKey)
        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)
        let isDestructive = PresentationMapping.isDestructiveDone(account)
        let doneLabel = L10n.doneActionLabel(doneSemantics: account?.capabilities.doneSemantics, language: lang)
        let transferItem = NotificationTransferItem(notification: notification)

        HStack(spacing: 0) {
            MailNotificationRowContent(
                notification: notification,
                actionFailure: actionFailure,
                showInlineRepo: showInlineRepo,
                language: lang,
                monochrome: monochrome,
                wrapTitle: wrapTitle,
                showRich: showRich,
                showNumber: showNumber,
                isInFlight: isInFlight,
                now: store.relativeClockDate
            )
        }
        .padding(.horizontal, 4)
        .padding(.vertical, 7)
        .alignmentGuide(.listRowSeparatorLeading) { dimensions in
            dimensions[.leading] + 49
        }
        .contentShape(Rectangle())
        .draggable(transferItem)
        .copyable([transferItem])
        // Apple Mail macOS convention: leading = Mark as Read (safe full-swipe), trailing = Done / Delete / Unsubscribe.
        .swipeActions(edge: .leading, allowsFullSwipe: true) {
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
            if canDone {
                Button(role: isDestructive ? .destructive : nil) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title,
                        host: .mainWindow,
                        undoManager: undoManager
                    )
                } label: {
                    Label(
                        doneLabel,
                        systemImage: isDestructive ? "trash" : L10n.doneActionSymbol(doneSemantics: account?.capabilities.doneSemantics)
                    )
                }
                .tint(isDestructive ? .red : .green)
            }
            if account?.capabilities.unsubscribeThread == true {
                Button(role: .destructive) {
                    store.requestUnsubscribeNotifications([notification], undoManager: undoManager)
                } label: {
                    Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(composedAccessibilityLabel(lang: lang))
        .accessibilityValue(L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang))
        .accessibilityAction {
            Task { await store.openNotification(accountId: notification.accountId, notificationId: notification.id) }
        }
        .accessibilityAction(named: Text(L10n.t("action.open_in_browser", language: lang))) {
            Task { await store.openNotification(accountId: notification.accountId, notificationId: notification.id) }
        }
        .accessibilityAction(named: Text(L10n.t("action.copy_link", language: lang))) {
            Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
        }
        .modifier(RowOptionalAccessibilityActions(
            store: store,
            notification: notification,
            account: account,
            host: .mainWindow,
            undoManager: undoManager,
            language: lang
        ))
    }

    private func composedAccessibilityLabel(lang: AppLanguage) -> String {
        var parts: [String] = [
            notification.title,
            L10n.subjectTypeLabel(notification.subjectType, language: lang),
            PresentationMapping.displayContainerName(notification.repoFullName),
        ]
        if let rawActor = notification.actorLogin {
            let actor = PresentationMapping.displayActorHandle(rawActor, forge: notification.forge)
            if !actor.isEmpty {
                parts.append(actor)
            }
        }
        parts.append(L10n.reasonTitle(notification.reason, language: lang))
        if notification.urgency == "urgent" || notification.urgency == "high" {
            parts.append(L10n.urgencyLabel(notification.urgency, language: lang))
        }
        if let comments = notification.commentCount, comments > 0 {
            parts.append(L10n.plural("a11y.comments_count", count: Int(comments), language: lang))
        }
        parts.append(PresentationMapping.relativeTime(fromEpochMs: notification.updatedAtEpochMs, language: lang))
        return parts.joined(separator: ", ")
    }
}

/// Shared optional named VoiceOver actions matching account/notification capabilities (`voiceover.md`).
struct RowOptionalAccessibilityActions: ViewModifier {
    let store: AppStore
    let notification: FfiNotification
    let account: FfiAccount?
    let host: PresentationHost
    let undoManager: UndoManager?
    let language: AppLanguage

    func body(content: Content) -> some View {
        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)
        let doneLabel = L10n.doneActionLabel(doneSemantics: account?.capabilities.doneSemantics, language: language)
        content
            .modifier(ConditionalA11yAction(enabled: notification.unread, title: L10n.t("action.mark_read", language: language)) {
                Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
            })
            .modifier(ConditionalA11yAction(enabled: canDone, title: doneLabel) {
                store.requestMarkAsDone(
                    accountId: notification.accountId,
                    ids: [notification.id],
                    title: notification.title,
                    host: host,
                    undoManager: undoManager
                )
            })
            .modifier(ConditionalA11yAction(
                enabled: account?.capabilities.unsubscribeThread == true,
                title: L10n.t("action.unsubscribe", language: language)
            ) {
                store.requestUnsubscribeNotifications([notification], undoManager: undoManager)
            })
            .modifier(ConditionalA11yAction(
                enabled: account?.capabilities.remoteResolve == true,
                title: L10n.t("action.resolve_remote", language: language)
            ) {
                store.requestResolveNotifications([notification], undoManager: undoManager)
            })
    }
}

private struct ConditionalA11yAction: ViewModifier {
    let enabled: Bool
    let title: String
    let action: () -> Void

    func body(content: Content) -> some View {
        if enabled {
            content.accessibilityAction(named: Text(title), action)
        } else {
            content
        }
    }
}

/// Pure value-typed child view inside the row's layout container so macOS `List`
/// propagates `@Environment(\.backgroundProminence)` reliably across focused selection
/// (`.increased`) and unfocused selection (`.standard`), honoring macOS Accent Color contrast.
private struct MailNotificationRowContent: View {
    let notification: FfiNotification
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool
    let language: AppLanguage
    let monochrome: Bool
    let wrapTitle: Bool
    let showRich: Bool
    let showNumber: Bool
    let isInFlight: Bool
    let now: Date

    @Environment(\.backgroundProminence) private var backgroundProminence
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let lang = language
        let isProminent = (backgroundProminence == .increased)
        let prominentFg = Color(nsColor: .alternateSelectedControlTextColor)

        HStack(alignment: .top, spacing: 9) {
            // Leading unread dot + calibrated semantic status badge
            HStack(spacing: 5) {
                Circle()
                    .fill(unreadDotColor(isProminent: isProminent, prominentFg: prominentFg))
                    .frame(width: 7, height: 7)
                    .accessibilityHidden(true)

                SubjectIconBadge(
                    subjectType: notification.subjectType,
                    state: notification.state,
                    unread: notification.unread,
                    monochrome: monochrome,
                    size: 24
                )
                .accessibilityHidden(true)
            }
            .padding(.top, 2)

            VStack(alignment: .leading, spacing: 3.5) {
                // Line 1: Semantic `.body` Notification Title + compact relative timestamp.
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(PresentationMapping.formattedTitle(
                        notification.title,
                        baseFont: .body.weight(notification.unread ? .semibold : .regular),
                        codeFont: .callout.weight(notification.unread ? .semibold : .regular).monospaced()
                    ))
                    .foregroundStyle(
                        isProminent
                            ? AnyShapeStyle(notification.unread ? prominentFg : prominentFg.opacity(0.84))
                            : AnyShapeStyle(notification.unread ? Color.primary : Color.secondary)
                    )
                    .lineSpacing(1.5)
                    .lineLimit(wrapTitle ? nil : 2)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)

                    if isInFlight {
                        ProgressView()
                            .controlSize(.mini)
                    } else {
                        Text(PresentationMapping.compactRelativeTime(
                            fromEpochMs: notification.updatedAtEpochMs,
                            language: lang,
                            now: now
                        ))
                        .font(.subheadline.monospacedDigit())
                        .foregroundStyle(isProminent ? AnyShapeStyle(prominentFg.opacity(0.84)) : AnyShapeStyle(.secondary))
                        .fixedSize()
                    }
                }

                // Line 2 (and deterministic Line 3 when rich signals exist — zero ViewThatFits resize thrashing)
                metadataBlock(lang: lang, isProminent: isProminent, prominentFg: prominentFg)

                if let failure = actionFailure {
                    Label(
                        L10n.errorDescription(failure.error.kind, language: lang),
                        systemImage: "exclamationmark.circle.fill"
                    )
                    .font(.caption)
                    .foregroundStyle(isProminent ? prominentFg : Color.red)
                    .padding(.top, 1)
                }
            }
        }
        .opacity(isInFlight ? 0.65 : 1.0)
    }

    private func unreadDotColor(isProminent: Bool, prominentFg: Color) -> Color {
        guard notification.unread else { return .clear }
        return isProminent ? prominentFg : .accentColor
    }

    private var hasRichSignals: Bool {
        guard showRich else { return false }
        return (notification.checksStatus != nil && notification.checksTotal > 0)
            || notification.reviewDecision != nil
            || (notification.commentCount ?? 0) > 0
    }

    private var formattedActor: String? {
        guard let raw = notification.actorLogin else { return nil }
        let formatted = PresentationMapping.displayActorHandle(raw, forge: notification.forge)
        return formatted.isEmpty ? nil : formatted
    }

    @ViewBuilder
    private func metadataBlock(lang: AppLanguage, isProminent: Bool, prominentFg: Color) -> some View {
        let secondaryStyle: AnyShapeStyle = isProminent
            ? AnyShapeStyle(prominentFg.opacity(0.86))
            : AnyShapeStyle(.secondary)

        VStack(alignment: .leading, spacing: 2.5) {
            HStack(alignment: .center, spacing: 5) {
                primaryMetadataTokens(lang: lang, isProminent: isProminent, prominentFg: prominentFg)
            }
            if hasRichSignals {
                HStack(alignment: .center, spacing: 5) {
                    richSignalTokens(lang: lang, isProminent: isProminent, prominentFg: prominentFg)
                }
            }
        }
        .font(.callout)
        .foregroundStyle(secondaryStyle)
    }

    @ViewBuilder
    private func primaryMetadataTokens(lang: AppLanguage, isProminent: Bool, prominentFg: Color) -> some View {
        let hasUrgency = (notification.urgency == "urgent" || notification.urgency == "high")
        let hasId = showNumber && !(notification.identifier?.isEmpty ?? true)
        let hasLeading = hasUrgency || showInlineRepo || hasId

        if hasUrgency {
            let uColor = PresentationMapping.urgencyColor(notification.urgency)
            let fg: Color = isProminent
                ? prominentFg
                : (colorScheme == .light ? uColor.mix(with: .black, by: 0.14) : uColor.mix(with: .white, by: 0.24))
            Text(L10n.urgencyLabel(notification.urgency, language: lang))
                .font(.caption.weight(.semibold))
                .foregroundStyle(fg)
                .padding(.horizontal, 5.5)
                .padding(.vertical, 1)
                .background(
                    (isProminent ? prominentFg.opacity(0.22) : uColor.opacity(colorScheme == .dark ? 0.20 : 0.14)),
                    in: Capsule()
                )
                .fixedSize()
            if showInlineRepo || hasId {
                Text("·").opacity(0.55).fixedSize().accessibilityHidden(true)
            }
        }

        if showInlineRepo {
            Text(PresentationMapping.displayContainerName(notification.repoName))
                .lineLimit(1)
                .truncationMode(.tail)
                .layoutPriority(1)
            if hasId {
                Text("·").opacity(0.55).fixedSize().accessibilityHidden(true)
            }
        }

        if showNumber, let ident = notification.identifier, !ident.isEmpty {
            Text(ident)
                .monospacedDigit()
                .fixedSize()
        }

        if hasLeading {
            Text("·").opacity(0.55).fixedSize().accessibilityHidden(true)
        }

        if let actor = formattedActor {
            Text(actor)
                .lineLimit(1)
                .truncationMode(.tail)
                .layoutPriority(1)
            Text("·").opacity(0.55).fixedSize().accessibilityHidden(true)
        }

        Text(L10n.reasonTitle(notification.reason, language: lang))
            .lineLimit(1)
            .truncationMode(.tail)
            .layoutPriority(1)
    }

    @ViewBuilder
    private func richSignalTokens(lang: AppLanguage, isProminent: Bool, prominentFg: Color) -> some View {
        let hasChecks = (notification.checksStatus != nil && notification.checksTotal > 0)
        let hasReview = (notification.reviewDecision != nil)

        if let checkStatus = notification.checksStatus, notification.checksTotal > 0 {
            let (sym, color): (String, Color) = switch checkStatus {
            case "success": ("checkmark.circle.fill", .green)
            case "failure": ("xmark.circle.fill", .red)
            default: ("clock.fill", .orange)
            }
            HStack(spacing: 2.5) {
                Image(systemName: sym)
                    .font(.caption)
                    .foregroundStyle(isProminent ? prominentFg : color)
                Text("\(notification.checksPassed)/\(notification.checksTotal)")
                    .monospacedDigit()
            }
            .fixedSize()
        }

        if let decision = notification.reviewDecision {
            let (sym, color): (String, Color) = switch decision {
            case "approved": ("checkmark.seal.fill", .green)
            case "changes_requested": ("exclamationmark.bubble.fill", .red)
            default: ("eye.fill", .orange)
            }
            if hasChecks {
                Text("·").opacity(0.55).fixedSize().accessibilityHidden(true)
            }
            Image(systemName: sym)
                .font(.caption)
                .foregroundStyle(isProminent ? prominentFg : color)
                .fixedSize()
        }

        if let comments = notification.commentCount, comments > 0 {
            if hasChecks || hasReview {
                Text("·").opacity(0.55).fixedSize().accessibilityHidden(true)
            }
            HStack(spacing: 2.5) {
                Image(systemName: "bubble.right")
                    .font(.caption2)
                Text("\(comments)")
                    .monospacedDigit()
            }
            .fixedSize()
        }
    }
}
