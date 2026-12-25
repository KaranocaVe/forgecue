import ForgeCueFFI
import SwiftUI

/// High-craft Menu Bar notification row rendered inside an `InsetSurfaceCard`.
///
/// Design invariants:
/// - Zero repo-name repetition when already grouped under a repository card header.
/// - Zero permanent accordion chevrons: clean right-aligned compact timestamp (`8h`) at rest;
///   hover or keyboard selection reveals quick triage controls (`Done`, `Read`, `Inspect`),
///   mirrored completely in context menu and keyboard shortcuts.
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
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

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
        let showQuickActions = isHovered || isExpanded || isSelected

        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 10) {
                // Leading unread dot + calibrated semantic status badge
                HStack(spacing: 5) {
                    Circle()
                        .fill(notification.unread ? Color.accentColor : Color.clear)
                        .frame(width: 6, height: 6)
                        .accessibilityHidden(true)

                    SubjectIconBadge(
                        subjectType: notification.subjectType,
                        state: notification.state,
                        unread: notification.unread,
                        monochrome: monochrome,
                        size: 26
                    )
                    .accessibilityLabel(L10n.subjectTypeLabel(notification.subjectType, language: lang))
                }
                .padding(.top, 1)

                // Center editorial text stack (100% layout-invariant on hover: timestamp stays
                // in layout while quick actions float in `.overlay(alignment: .topTrailing)`,
                // eliminating text re-wrapping and list-height bounce on pointer movement).
                VStack(alignment: .leading, spacing: 3) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(PresentationMapping.formattedTitle(
                            notification.title,
                            baseFont: .system(size: 13, weight: notification.unread ? .medium : .regular),
                            codeFont: .system(size: 12, weight: notification.unread ? .medium : .regular, design: .monospaced)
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
                        .foregroundStyle(.tertiary)
                        .fixedSize()
                        .opacity(showQuickActions ? 0 : 1)
                        .accessibilityHidden(showQuickActions)
                    }

                    metadataLine(lang: lang)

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
            .padding(.horizontal, 11)
            .padding(.vertical, 9)
            .contentShape(Rectangle())
            .onTapGesture {
                onOpen()
            }
            .overlay(alignment: .topTrailing) {
                if showQuickActions {
                    quickActionCluster(lang: lang)
                        .padding(.top, 5)
                        .padding(.trailing, 7)
                }
            }

            if isExpanded {
                expandedDetailTray(lang: lang)
                    .padding(.leading, 48)
                    .padding(.trailing, 12)
                    .padding(.bottom, 10)
            }
        }
        .background(rowBackground, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .padding(.horizontal, 3)
        .padding(.vertical, 2)
        .onHover { hovering in
            isHovered = hovering
        }
        .contextMenu {
            notificationContextMenu(lang: lang)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(notification.repoFullName), \(notification.title)")
        .accessibilityValue(L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang))
        .accessibilityAddTraits(.isButton)
    }

    // MARK: - Row Surface Highlight

    private var rowBackground: Color {
        if isSelected {
            return Color.accentColor.opacity(colorScheme == .dark ? 0.22 : 0.13)
        }
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.065 : 0.045)
        }
        return .clear
    }

    // MARK: - Calm Single-Line Metadata (Zero Repo Duplication)

    @ViewBuilder
    private func metadataLine(lang: AppLanguage) -> some View {
        let showRich = store.config.ui.showPills && store.config.settings.detailedNotifications
        let tokens = metadataTextSegments(lang: lang)

        HStack(spacing: 5) {
            if notification.urgency == "urgent" || notification.urgency == "high" {
                HStack(spacing: 2) {
                    Image(systemName: PresentationMapping.urgencySymbol(notification.urgency))
                        .font(.system(size: 9.5, weight: .bold))
                    Text(L10n.urgencyLabel(notification.urgency, language: lang))
                        .font(.system(size: 11, weight: .semibold))
                }
                .foregroundStyle(PresentationMapping.urgencyColor(notification.urgency))
                .fixedSize()
            }

            if !tokens.isEmpty {
                Text(tokens.joined(separator: " · "))
                    .font(.system(size: 11.5))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }

            if showRich {
                if let checkStatus = notification.checksStatus, notification.checksTotal > 0 {
                    let (sym, color): (String, Color) = switch checkStatus {
                    case "success": ("checkmark.circle.fill", .green)
                    case "failure": ("xmark.circle.fill", .red)
                    default: ("clock.fill", .orange)
                    }
                    HStack(spacing: 2) {
                        Image(systemName: sym)
                            .foregroundStyle(color)
                        Text("\(notification.checksPassed)/\(notification.checksTotal)")
                            .monospacedDigit()
                    }
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                }

                if let decision = notification.reviewDecision {
                    let (sym, color, key): (String, Color, String) = switch decision {
                    case "approved": ("checkmark.seal.fill", .green, "review.approved")
                    case "changes_requested": ("exclamationmark.bubble.fill", .red, "review.changes_requested")
                    default: ("eye.fill", .orange, "review.review_required")
                    }
                    Image(systemName: sym)
                        .font(.system(size: 11))
                        .foregroundStyle(color)
                        .accessibilityLabel(L10n.t(key, language: lang))
                }

                if let comments = notification.commentCount, comments > 0 {
                    HStack(spacing: 2) {
                        Image(systemName: "bubble.right")
                        Text("\(comments)")
                            .monospacedDigit()
                    }
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                }
            }
        }
    }

    private func metadataTextSegments(lang: AppLanguage) -> [String] {
        var parts: [String] = []
        if showInlineRepo {
            parts.append(notification.repoName)
        }
        if store.config.ui.showNumber, let ident = notification.identifier {
            parts.append(ident)
        }
        if let actor = notification.actorLogin {
            parts.append("@\(actor)")
        }
        parts.append(L10n.reasonTitle(notification.reason, language: lang))
        return parts
    }

    // MARK: - Floating Hover / Selection Quick Triage Cluster (Zero Layout Reflow)

    private func quickActionCluster(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)

        return HStack(spacing: 1) {
            if notification.unread {
                if account?.capabilities.markAsDone == true {
                    CompactHoverIconButton(
                        systemImage: "checkmark",
                        helpText: L10n.t("action.mark_done", language: lang),
                        symbolWeight: .semibold
                    ) {
                        Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                    }
                }

                CompactHoverIconButton(
                    systemImage: "envelope.open",
                    helpText: L10n.t("action.mark_read", language: lang)
                ) {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                }
            }

            CompactHoverIconButton(
                systemImage: isExpanded ? "info.circle.fill" : "info.circle",
                helpText: L10n.t(isExpanded ? "action.hide_details" : "action.inspect", language: lang)
            ) {
                onToggleExpand()
            }
        }
        .padding(.horizontal, 3)
        .padding(.vertical, 2)
        .background(quickActionBackdrop, in: Capsule())
        .overlay(
            Capsule()
                .strokeBorder(
                    increased
                        ? Color.primary.opacity(0.38)
                        : Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09),
                    lineWidth: increased ? 1 : 0.5
                )
        )
        .shadow(
            color: Color.black.opacity(colorScheme == .dark ? 0.30 : 0.08),
            radius: 3,
            x: 0,
            y: 1
        )
    }

    private var quickActionBackdrop: Color {
        if reduceTransparency {
            return Color(nsColor: .controlBackgroundColor)
        }
        return colorScheme == .light
            ? Color.white.opacity(0.96)
            : Color(red: 0.16, green: 0.16, blue: 0.18).opacity(0.96)
    }

    // MARK: - On-Demand Inline Detail Tray

    private func expandedDetailTray(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if let excerpt = notification.excerpt?.trimmingCharacters(in: .whitespacesAndNewlines),
               !excerpt.isEmpty
            {
                Text(excerpt)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(3)
                    .fixedSize(horizontal: false, vertical: true)
            }

            if !notification.labels.isEmpty {
                FlowLayout(spacing: 5, lineSpacing: 5) {
                    ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                        HStack(spacing: 4) {
                            Circle()
                                .fill(PresentationMapping.labelSwatchColor(label.colorHex))
                                .frame(width: 6.5, height: 6.5)
                            Text(label.name)
                                .font(.caption)
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                        }
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2.5)
                        .background(
                            Color.primary.opacity(colorScheme == .dark ? 0.09 : 0.055),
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
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2.5)
                            .background(
                                Color.primary.opacity(colorScheme == .dark ? 0.09 : 0.055),
                                in: Capsule()
                            )
                    }
                }
            }

            HStack(spacing: 6) {
                Button {
                    onOpen()
                } label: {
                    Label(L10n.t("action.open", language: lang), systemImage: "arrow.up.right.square")
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)

                if notification.unread {
                    if account?.capabilities.markAsDone == true {
                        Button {
                            Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                        } label: {
                            Label(L10n.t("action.done", language: lang), systemImage: "checkmark")
                        }
                        .controlSize(.small)
                    }

                    Button {
                        Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Label(L10n.t("action.read", language: lang), systemImage: "envelope.open")
                    }
                    .controlSize(.small)
                }

                Spacer(minLength: 4)

                if account?.capabilities.remoteResolve == true {
                    Button {
                        Task { await store.resolveNotifications(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Image(systemName: "checkmark.shield")
                    }
                    .controlSize(.small)
                    .help(L10n.t("action.resolve_remote", language: lang))
                    .accessibilityLabel(L10n.t("action.resolve_remote", language: lang))
                }

                if account?.capabilities.unsubscribeThread == true {
                    Button {
                        Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                    } label: {
                        Image(systemName: "bell.slash")
                    }
                    .controlSize(.small)
                    .help(L10n.t("action.unsubscribe", language: lang))
                    .accessibilityLabel(L10n.t("action.unsubscribe", language: lang))
                }

                Button {
                    Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
                } label: {
                    Image(systemName: "link")
                }
                .controlSize(.small)
                .help(L10n.t("action.copy_link", language: lang))
                .accessibilityLabel(L10n.t("action.copy_link", language: lang))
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
}
