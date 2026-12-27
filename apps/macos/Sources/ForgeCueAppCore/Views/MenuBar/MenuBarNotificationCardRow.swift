import ForgeCueFFI
import SwiftUI

/// Concentric macOS 26/27 Menu Bar notification row rendered inside a `16pt` `InsetSurfaceCard`.
///
/// Design invariants:
/// - Concentric inner selection/hover corner radius (`12pt` inside `16pt` card with `4pt` inset).
/// - Apple solid-circle status badge (`28×28pt`) + pure SF Pro typography (zero CSS boxes).
/// - Layout-invariant hover quick actions (collapsed only) + soft capsule detail tray when expanded.
public struct MenuBarNotificationCardRow: View {
    let store: AppStore
    let notification: FfiNotification
    let account: FfiAccount?
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool
    let isSelected: Bool
    let isExpanded: Bool
    let onToggleExpand: () -> Void
    let onOpen: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.self) private var environment
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(
        store: AppStore,
        notification: FfiNotification,
        account: FfiAccount?,
        actionFailure: FfiActionFailure?,
        showInlineRepo: Bool,
        isSelected: Bool,
        isExpanded: Bool,
        onToggleExpand: @escaping () -> Void,
        onOpen: @escaping () -> Void
    ) {
        self.store = store
        self.notification = notification
        self.account = account
        self.actionFailure = actionFailure
        self.showInlineRepo = showInlineRepo
        self.isSelected = isSelected
        self.isExpanded = isExpanded
        self.onToggleExpand = onToggleExpand
        self.onOpen = onOpen
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let monochrome = !store.config.ui.showStatusIconColors
        let showQuickActions = (isHovered || isSelected) && !isExpanded

        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 10) {
                // Leading unread dot + 28pt Apple Control Center solid-circle badge
                HStack(spacing: 5) {
                    Circle()
                        .fill(
                            notification.unread
                                ? (isSelected && colorScheme == .dark
                                    ? Color.accentColor.mix(with: .white, by: 0.35)
                                    : Color.accentColor)
                                : Color.clear
                        )
                        .frame(width: 6, height: 6)
                        .accessibilityHidden(true)

                    SubjectIconBadge(
                        subjectType: notification.subjectType,
                        state: notification.state,
                        unread: notification.unread,
                        monochrome: monochrome,
                        size: 28
                    )
                    .accessibilityLabel(L10n.subjectTypeLabel(notification.subjectType, language: lang))
                }
                .padding(.top, 1)

                VStack(alignment: .leading, spacing: 3.5) {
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
                        .font(.subheadline.monospacedDigit())
                        .foregroundStyle(.secondary)
                        .fixedSize()
                    }

                    metadataLine(lang: lang)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .overlay(alignment: .bottomTrailing) {
                            if showQuickActions {
                                quickActionCluster(lang: lang)
                                    .offset(x: 2, y: 2)
                            }
                        }

                    if let failure = actionFailure {
                        Label(
                            L10n.errorDescription(failure.error.kind, language: lang),
                            systemImage: "exclamationmark.circle.fill"
                        )
                        .font(.caption)
                        .foregroundStyle(.red)
                        .padding(.top, 1)
                    }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 10)
            .contentShape(Rectangle())
            .onTapGesture {
                onOpen()
            }

            if isExpanded {
                expandedDetailTray(lang: lang)
                    .padding(.leading, 14)
                    .padding(.trailing, 12)
                    .padding(.bottom, 10)
            }
        }
        .background(rowBackground, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .padding(.horizontal, 4)
        .padding(.vertical, 2)
        .onHover { hovering in
            isHovered = hovering
        }
        .contextMenu {
            notificationContextMenu(lang: lang)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(PresentationMapping.displayContainerName(notification.repoFullName)), \(notification.title)")
        .accessibilityValue(L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang))
        .accessibilityAddTraits(.isButton)
    }

    // MARK: - Row Surface Highlight

    private var rowBackground: Color {
        if isSelected {
            return Color.accentColor.opacity(colorScheme == .dark ? 0.24 : 0.10)
        }
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.045)
        }
        return .clear
    }

    // MARK: - Pure SF Pro Structured Metadata (Zero Identifier Crushing)

    private var hasRichSignals: Bool {
        let showRich = store.config.ui.showPills && (store.config.settings.detailedNotifications || notification.enriched)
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
    private func metadataLine(lang: AppLanguage) -> some View {
        let dotColor = isSelected ? Color.primary.opacity(0.60) : Color.secondary.opacity(0.70)

        if hasRichSignals {
            ViewThatFits(in: .horizontal) {
                // 1. Single untruncated line when width comfortably holds all tokens
                HStack(spacing: 4) {
                    primaryMetadataTokens(lang: lang, dotColor: dotColor, fixedAll: true)
                    Text("·")
                        .font(.callout)
                        .foregroundStyle(dotColor)
                        .fixedSize()
                    richSignalTokens(lang: lang, dotColor: dotColor)
                }

                // 2. Clean 2-line split so #id, actor, and reason never crush into fragments
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 4) {
                        primaryMetadataTokens(lang: lang, dotColor: dotColor, fixedAll: false)
                    }
                    HStack(spacing: 4) {
                        richSignalTokens(lang: lang, dotColor: dotColor)
                    }
                }
            }
        } else {
            HStack(spacing: 4) {
                primaryMetadataTokens(lang: lang, dotColor: dotColor, fixedAll: false)
            }
        }
    }

    @ViewBuilder
    private func primaryMetadataTokens(lang: AppLanguage, dotColor: Color, fixedAll: Bool) -> some View {
        let textStyle = isSelected ? Color.primary.opacity(0.84) : Color.secondary

        if notification.urgency == "urgent" || notification.urgency == "high" {
            let tint = PresentationMapping.urgencyColor(notification.urgency)
            let resolvedTint = tint.resolve(in: environment)
            let selectedRgb = PresentationMapping.accessibleWhiteTextRgb(
                red: Double(resolvedTint.red),
                green: Double(resolvedTint.green),
                blue: Double(resolvedTint.blue),
                targetContrast: 4.7
            )
            let selectedBg = Color(.sRGB, red: selectedRgb.red, green: selectedRgb.green, blue: selectedRgb.blue, opacity: 1.0)
            let fg: Color = isSelected
                ? .white
                : (colorScheme == .light ? tint.mix(with: .black, by: 0.14) : tint.mix(with: .white, by: 0.28))
            HStack(spacing: 2.5) {
                Image(systemName: PresentationMapping.urgencySymbol(notification.urgency))
                    .font(.system(size: 9, weight: .bold))
                Text(L10n.urgencyLabel(notification.urgency, language: lang))
                    .font(.system(size: 10.5, weight: .semibold))
            }
            .foregroundStyle(fg)
            .padding(.horizontal, 6)
            .padding(.vertical, 1.5)
            .background(
                isSelected
                    ? selectedBg
                    : tint.opacity(colorScheme == .dark ? 0.22 : 0.13),
                in: Capsule()
            )
            .overlay {
                if colorScheme == .dark && !isSelected {
                    Capsule().strokeBorder(tint.opacity(0.35), lineWidth: 0.5)
                }
            }
            .fixedSize()
        }

        if showInlineRepo {
            let repoText = Text(PresentationMapping.displayContainerName(notification.repoName))
                .font(.callout)
                .foregroundStyle(textStyle)
                .lineLimit(1)
                .truncationMode(.tail)
            if fixedAll {
                repoText.fixedSize()
            } else {
                repoText.layoutPriority(0)
            }
            Text("·")
                .font(.callout)
                .foregroundStyle(dotColor)
                .fixedSize()
        }

        if store.config.ui.showNumber, let ident = notification.identifier, !ident.isEmpty {
            Text(ident)
                .font(.callout.monospacedDigit())
                .foregroundStyle(textStyle)
                .fixedSize()
            Text("·")
                .font(.callout)
                .foregroundStyle(dotColor)
                .fixedSize()
        }

        if let actor = formattedActor {
            let actorText = Text(actor)
                .font(.callout)
                .foregroundStyle(textStyle)
                .lineLimit(1)
                .truncationMode(.tail)
            if fixedAll {
                actorText.fixedSize()
            } else {
                actorText.layoutPriority(1)
            }
            Text("·")
                .font(.callout)
                .foregroundStyle(dotColor)
                .fixedSize()
        }

        let reasonText = Text(L10n.reasonTitle(notification.reason, language: lang))
            .font(.callout)
            .foregroundStyle(textStyle)
            .lineLimit(1)
            .truncationMode(.tail)
        if fixedAll {
            reasonText.fixedSize()
        } else {
            reasonText.layoutPriority(1)
        }
    }

    @ViewBuilder
    private func richSignalTokens(lang: AppLanguage, dotColor: Color) -> some View {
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
                    .foregroundStyle(color)
                Text("\(notification.checksPassed)/\(notification.checksTotal)")
                    .monospacedDigit()
            }
            .font(.system(size: 11))
            .foregroundStyle(.secondary)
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
                    .font(.callout)
                    .foregroundStyle(dotColor)
                    .fixedSize()
            }
            Image(systemName: sym)
                .font(.system(size: 11))
                .foregroundStyle(color)
                .accessibilityLabel(L10n.t(key, language: lang))
                .fixedSize()
        }

        if let comments = notification.commentCount, comments > 0 {
            if hasChecks || hasReview {
                Text("·")
                    .font(.callout)
                    .foregroundStyle(dotColor)
                    .fixedSize()
            }
            HStack(spacing: 2.5) {
                Image(systemName: "bubble.right")
                Text("\(comments)")
                    .monospacedDigit()
            }
            .font(.system(size: 11))
            .foregroundStyle(.secondary)
            .fixedSize()
        }
    }

    // MARK: - Quiet Hover Quick Triage Capsule (Zero Heavy Shadow, Zero Glass-on-Glass)

    private func quickActionCluster(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)
        let isDestructive = PresentationMapping.isDestructiveDone(account)
        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)

        return HStack(spacing: 1) {
            if !isDestructive && canDone {
                CompactHoverIconButton(
                    systemImage: L10n.doneActionSymbol(doneSemantics: account?.capabilities.doneSemantics),
                    helpText: L10n.doneActionLabel(doneSemantics: account?.capabilities.doneSemantics, language: lang),
                    symbolWeight: .semibold
                ) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title
                    )
                }
            }

            if notification.unread {
                CompactHoverIconButton(
                    systemImage: "envelope.open",
                    helpText: L10n.t("action.mark_read", language: lang)
                ) {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                }
            }

            CompactHoverIconButton(
                systemImage: "info.circle",
                helpText: L10n.t("action.inspect", language: lang)
            ) {
                onToggleExpand()
            }
        }
        .padding(.horizontal, 2)
        .padding(.vertical, 1)
        .background(
            colorScheme == .light
                ? Color.white.opacity(0.88)
                : Color(red: 0.22, green: 0.23, blue: 0.26, opacity: 0.88),
            in: Capsule()
        )
        .overlay {
            if increased {
                Capsule()
                    .strokeBorder(Color.primary.opacity(0.42), lineWidth: 1)
            } else if colorScheme == .dark {
                Capsule()
                    .strokeBorder(Color.white.opacity(0.12), lineWidth: 0.5)
            }
        }
    }

    // MARK: - Calendar-Style Soft Capsule Inline Detail Tray

    private func expandedDetailTray(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if let excerpt = notification.excerpt?.trimmingCharacters(in: .whitespacesAndNewlines),
               !excerpt.isEmpty
            {
                Text(PresentationMapping.formattedTitle(
                    excerpt,
                    baseFont: .caption,
                    codeFont: .caption.monospaced()
                ))
                .foregroundStyle(.secondary)
                .lineLimit(3)
                .fixedSize(horizontal: false, vertical: true)
            }
            if !notification.labels.isEmpty {
                FlowLayout(spacing: 5, lineSpacing: 5) {
                    ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                        HStack(spacing: 4) {
                            Circle()
                                .fill(PresentationMapping.labelSwatchColor(label.colorHex, colorScheme: colorScheme))
                                .overlay(
                                    Circle().strokeBorder(
                                        colorScheme == .dark ? Color.white.opacity(0.35) : Color.primary.opacity(0.14),
                                        lineWidth: 0.5
                                    )
                                )
                                .frame(width: 6.5, height: 6.5)
                            Text(label.name)
                                .font(.caption.weight(.medium))
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                        }
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(
                            Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.06),
                            in: Capsule()
                        )
                    }
                }
            }

            if !notification.reactions.isEmpty {
                FlowLayout(spacing: 5, lineSpacing: 5) {
                    ForEach(Array(notification.reactions.enumerated()), id: \.offset) { _, rx in
                        Text("\(PresentationMapping.reactionEmoji(for: rx.content)) \(rx.count)")
                            .font(.caption.monospacedDigit())
                            .padding(.horizontal, 8)
                            .padding(.vertical, 3)
                            .background(
                                Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.06),
                                in: Capsule()
                            )
                    }
                }
            }

            HStack(spacing: 4) {
                let isDestructive = PresentationMapping.isDestructiveDone(account)
                let canDone = PresentationMapping.canMarkAsDone(notification, account: account)

                AppleCapsuleActionButton(prominent: true, compact: true) {
                    onOpen()
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "arrow.up.right.square")
                            .font(.system(size: 10.5, weight: .semibold))
                        Text(L10n.t("action.open", language: lang))
                    }
                    .fixedSize()
                }

                if !isDestructive && canDone {
                    AppleCapsuleActionButton(prominent: false, compact: true) {
                        store.requestMarkAsDone(
                            accountId: notification.accountId,
                            ids: [notification.id],
                            title: notification.title
                        )
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: L10n.doneActionSymbol(doneSemantics: account?.capabilities.doneSemantics))
                                .font(.system(size: 10.5, weight: .semibold))
                            Text(L10n.doneActionLabel(doneSemantics: account?.capabilities.doneSemantics, short: true, language: lang))
                        }
                        .fixedSize()
                    }
                }

                if notification.unread {
                    AppleCapsuleActionButton(prominent: false, compact: true) {
                        Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: "envelope.open")
                                .font(.system(size: 10.5, weight: .semibold))
                            Text(L10n.t("action.read", language: lang))
                        }
                        .fixedSize()
                    }
                }

                Spacer(minLength: 4)

                HStack(spacing: 3) {
                    if isDestructive {
                        CompactHoverIconButton(
                            systemImage: "trash",
                            helpText: L10n.doneActionLabel(doneSemantics: "delete_remote", language: lang),
                            tint: .red
                        ) {
                            store.requestMarkAsDone(
                                accountId: notification.accountId,
                                ids: [notification.id],
                                title: notification.title
                            )
                        }
                        .background(Color.red.opacity(colorScheme == .dark ? 0.20 : 0.10), in: Circle())
                    }

                    if account?.capabilities.remoteResolve == true {
                        CompactHoverIconButton(
                            systemImage: "checkmark.shield",
                            helpText: L10n.t("action.resolve_remote", language: lang)
                        ) {
                            Task { await store.resolveNotifications(accountId: notification.accountId, ids: [notification.id]) }
                        }
                        .background(Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.068), in: Circle())
                    }

                    if account?.capabilities.unsubscribeThread == true {
                        CompactHoverIconButton(
                            systemImage: "bell.slash",
                            helpText: L10n.t("action.unsubscribe", language: lang)
                        ) {
                            Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                        }
                        .background(Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.068), in: Circle())
                    }

                    CompactHoverIconButton(
                        systemImage: "link",
                        helpText: L10n.t("action.copy_link", language: lang)
                    ) {
                        Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
                    }
                    .background(Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.068), in: Circle())

                    CompactHoverIconButton(
                        systemImage: "chevron.up",
                        helpText: L10n.t("action.hide_details", language: lang)
                    ) {
                        onToggleExpand()
                    }
                    .background(Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.068), in: Circle())
                }
            }
        }
        .padding(.top, 2)
    }

    // MARK: - Complete Contextual Menu (Full Touch & Pointer Parity)

    @ViewBuilder
    private func notificationContextMenu(lang: AppLanguage) -> some View {
        Button {
            onOpen()
        } label: {
            Label(L10n.t("action.open_in_browser", language: lang), systemImage: "arrow.up.right.square")
        }

        Button {
            onToggleExpand()
        } label: {
            Label(
                L10n.t(isExpanded ? "action.hide_details" : "action.inspect", language: lang),
                systemImage: isExpanded ? "info.circle.fill" : "info.circle"
            )
        }

        Button {
            Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
        } label: {
            Label(L10n.t("action.copy_link", language: lang), systemImage: "link")
        }

        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)
        let isDestructive = PresentationMapping.isDestructiveDone(account)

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
}
