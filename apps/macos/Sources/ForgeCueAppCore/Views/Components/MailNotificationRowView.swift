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

        // Concrete layout container above `MailNotificationRowContent` guarantees macOS
        // SwiftUI `List` propagates `@Environment(\.backgroundProminence)` (`.increased` on
        // focused accent selection, `.standard` on unfocused grey selection) into the child view.
        HStack(spacing: 0) {
            MailNotificationRowContent(
                notification: notification,
                actionFailure: actionFailure,
                showInlineRepo: showInlineRepo,
                language: lang,
                monochrome: monochrome,
                wrapTitle: wrapTitle,
                showRich: showRich,
                showNumber: showNumber
            )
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
}

/// Pure value-typed child view inside the row's layout container so macOS `List`
/// propagates `@Environment(\.backgroundProminence)` reliably across focused blue
/// selection (`.increased`) and unfocused grey selection (`.standard`).
private struct MailNotificationRowContent: View {
    let notification: FfiNotification
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool
    let language: AppLanguage
    let monochrome: Bool
    let wrapTitle: Bool
    let showRich: Bool
    let showNumber: Bool

    @Environment(\.backgroundProminence) private var backgroundProminence
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let lang = language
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
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(PresentationMapping.formattedTitle(
                        notification.title,
                        baseFont: .system(size: 13, weight: notification.unread ? .semibold : .regular),
                        codeFont: .system(size: 11.5, weight: notification.unread ? .semibold : .regular, design: .monospaced)
                    ))
                    .foregroundStyle(
                        isProminent
                            ? AnyShapeStyle(notification.unread ? Color.white : Color.white.opacity(0.84))
                            : AnyShapeStyle(notification.unread ? Color.primary : Color.secondary)
                    )
                    .lineSpacing(1.5)
                    .lineLimit(wrapTitle ? nil : 2)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, alignment: .leading)

                    Text(PresentationMapping.compactRelativeTime(
                        fromEpochMs: notification.updatedAtEpochMs,
                        language: lang
                    ))
                    .font(.system(size: 11.5).monospacedDigit())
                    .foregroundStyle(isProminent ? AnyShapeStyle(Color.white.opacity(0.84)) : AnyShapeStyle(.secondary))
                    .fixedSize()
                }

                // Line 2: Calm structured metadata (adapts cleanly without single-char crushing)
                metadataBlock(lang: lang, isProminent: isProminent)

                if let failure = actionFailure {
                    Label(
                        L10n.errorDescription(failure.error.kind, language: lang),
                        systemImage: "exclamationmark.circle.fill"
                    )
                    .font(.caption)
                    .foregroundStyle(isProminent ? Color.white : Color.red)
                    .padding(.top, 1)
                }
            }
        }
    }

    private func unreadDotColor(isProminent: Bool) -> Color {
        guard notification.unread else { return .clear }
        return isProminent ? .white : .accentColor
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
    private func metadataBlock(lang: AppLanguage, isProminent: Bool) -> some View {
        let secondaryStyle: AnyShapeStyle = isProminent
            ? AnyShapeStyle(Color.white.opacity(0.86))
            : AnyShapeStyle(.secondary)

        Group {
            if hasRichSignals {
                ViewThatFits(in: .horizontal) {
                    // 1. Single untruncated line when width permits
                    HStack(alignment: .center, spacing: 5) {
                        primaryMetadataTokens(lang: lang, isProminent: isProminent, fixedAll: true)
                        Text("·")
                            .opacity(0.55)
                            .fixedSize()
                        richSignalTokens(lang: lang, isProminent: isProminent)
                    }

                    // 2. Clean 2-line split when primary metadata fits untruncated on line 1
                    VStack(alignment: .leading, spacing: 2.5) {
                        HStack(alignment: .center, spacing: 5) {
                            primaryMetadataTokens(lang: lang, isProminent: isProminent, fixedAll: true)
                        }
                        HStack(alignment: .center, spacing: 5) {
                            richSignalTokens(lang: lang, isProminent: isProminent)
                        }
                    }

                    // 3. Compact 2-line split when inline repo + urgency + #id + actor + reason is tight
                    if showInlineRepo {
                        VStack(alignment: .leading, spacing: 2.5) {
                            HStack(alignment: .center, spacing: 5) {
                                leadingIdentityTokens(lang: lang, isProminent: isProminent, fixedAll: false)
                            }
                            HStack(alignment: .center, spacing: 5) {
                                trailingContextTokens(lang: lang, fixedAll: false)
                                Text("·")
                                    .opacity(0.55)
                                    .fixedSize()
                                richSignalTokens(lang: lang, isProminent: isProminent)
                            }
                        }
                    }

                    // 4. Fallback 2-line split allowing graceful tail truncation without 1-char crushing
                    VStack(alignment: .leading, spacing: 2.5) {
                        HStack(alignment: .center, spacing: 5) {
                            primaryMetadataTokens(lang: lang, isProminent: isProminent, fixedAll: false)
                        }
                        HStack(alignment: .center, spacing: 5) {
                            richSignalTokens(lang: lang, isProminent: isProminent)
                        }
                    }
                }
            } else if showInlineRepo {
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center, spacing: 5) {
                        primaryMetadataTokens(lang: lang, isProminent: isProminent, fixedAll: true)
                    }
                    VStack(alignment: .leading, spacing: 2.5) {
                        HStack(alignment: .center, spacing: 5) {
                            leadingIdentityTokens(lang: lang, isProminent: isProminent, fixedAll: false)
                        }
                        HStack(alignment: .center, spacing: 5) {
                            trailingContextTokens(lang: lang, fixedAll: false)
                        }
                    }
                }
            } else {
                HStack(alignment: .center, spacing: 5) {
                    primaryMetadataTokens(lang: lang, isProminent: isProminent, fixedAll: false)
                }
            }
        }
        .font(.callout)
        .foregroundStyle(secondaryStyle)
    }

    @ViewBuilder
    private func leadingIdentityTokens(lang: AppLanguage, isProminent: Bool, fixedAll: Bool) -> some View {
        let hasUrgency = (notification.urgency == "urgent" || notification.urgency == "high")
        let hasId = showNumber && !(notification.identifier?.isEmpty ?? true)

        if hasUrgency {
            let uColor = PresentationMapping.urgencyColor(notification.urgency)
            let fg: Color = isProminent
                ? .white
                : (colorScheme == .light ? uColor.mix(with: .black, by: 0.14) : uColor.mix(with: .white, by: 0.24))
            Text(L10n.urgencyLabel(notification.urgency, language: lang))
                .font(.system(size: 10.5, weight: .semibold))
                .foregroundStyle(fg)
                .padding(.horizontal, 5.5)
                .padding(.vertical, 1)
                .background(
                    (isProminent ? Color.white.opacity(0.24) : uColor.opacity(colorScheme == .dark ? 0.20 : 0.14)),
                    in: Capsule()
                )
                .fixedSize()
            if showInlineRepo || hasId {
                Text("·")
                    .opacity(0.55)
                    .fixedSize()
            }
        }

        if showInlineRepo {
            let repoText = Text(PresentationMapping.displayContainerName(notification.repoName))
                .lineLimit(1)
                .truncationMode(.tail)
            if fixedAll {
                repoText.fixedSize()
            } else {
                repoText.layoutPriority(1)
            }
            if hasId {
                Text("·")
                    .opacity(0.55)
                    .fixedSize()
            }
        }

        if showNumber, let ident = notification.identifier, !ident.isEmpty {
            Text(ident)
                .monospacedDigit()
                .fixedSize()
        }
    }

    @ViewBuilder
    private func trailingContextTokens(lang: AppLanguage, fixedAll: Bool) -> some View {
        if let actor = formattedActor {
            let actorText = Text(actor)
                .lineLimit(1)
                .truncationMode(.tail)
            if fixedAll {
                actorText.fixedSize()
            } else {
                actorText.layoutPriority(1)
            }
            Text("·")
                .opacity(0.55)
                .fixedSize()
        }

        let reasonText = Text(L10n.reasonTitle(notification.reason, language: lang))
            .lineLimit(1)
            .truncationMode(.tail)
        if fixedAll {
            reasonText.fixedSize()
        } else {
            reasonText.layoutPriority(1)
        }
    }

    @ViewBuilder
    private func primaryMetadataTokens(lang: AppLanguage, isProminent: Bool, fixedAll: Bool) -> some View {
        let hasLeading = (notification.urgency == "urgent" || notification.urgency == "high")
            || showInlineRepo
            || (showNumber && !(notification.identifier?.isEmpty ?? true))

        leadingIdentityTokens(lang: lang, isProminent: isProminent, fixedAll: fixedAll)
        if hasLeading {
            Text("·")
                .opacity(0.55)
                .fixedSize()
        }
        trailingContextTokens(lang: lang, fixedAll: fixedAll)
    }

    @ViewBuilder
    private func richSignalTokens(lang: AppLanguage, isProminent: Bool) -> some View {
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
                    .font(.system(size: 11))
                    .foregroundStyle(isProminent ? Color.white : color)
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
            if hasChecks {
                Text("·")
                    .opacity(0.55)
                    .fixedSize()
            }
            Image(systemName: sym)
                .font(.system(size: 11))
                .foregroundStyle(isProminent ? Color.white : color)
                .accessibilityLabel(L10n.t(key, language: lang))
                .fixedSize()
        }

        if let comments = notification.commentCount, comments > 0 {
            if hasChecks || hasReview {
                Text("·")
                    .opacity(0.55)
                    .fixedSize()
            }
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
