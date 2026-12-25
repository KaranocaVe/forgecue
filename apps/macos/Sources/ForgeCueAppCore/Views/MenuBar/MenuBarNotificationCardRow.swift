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
        // Only reveal floating quick triage controls when collapsed (never float a stray circle
        // over the metadata line when the inline detail tray is already open).
        let showQuickActions = (isHovered || isSelected) && !isExpanded

        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 10) {
                // Leading unread dot + Apple solid-circle status badge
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
                .padding(.top, 2)

                // Center editorial text stack (100% layout-invariant on hover: title AND timestamp
                // stay completely untouched while quick actions float cleanly at `.bottomTrailing`
                // over the open metadata trailing area, eliminating both reflow and title slicing).
                VStack(alignment: .leading, spacing: 3) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(PresentationMapping.formattedTitle(
                            notification.title,
                            baseFont: .system(size: 13, weight: notification.unread ? .medium : .regular),
                            codeFont: .system(size: 11.5, weight: notification.unread ? .medium : .regular, design: .monospaced)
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
                        .mask {
                            if showQuickActions {
                                HStack(spacing: 0) {
                                    Rectangle()
                                    LinearGradient(
                                        colors: [.black, .clear],
                                        startPoint: .leading,
                                        endPoint: .trailing
                                    )
                                    .frame(width: 24)
                                    Color.clear.frame(width: 78)
                                }
                            } else {
                                Rectangle()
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
            .padding(.vertical, 9)
            .contentShape(Rectangle())
            .onTapGesture {
                onOpen()
            }
            .overlay(alignment: .bottomTrailing) {
                if showQuickActions {
                    quickActionCluster(lang: lang)
                        .padding(.bottom, 5)
                        .padding(.trailing, 7)
                }
            }

            if isExpanded {
                expandedDetailTray(lang: lang)
                    // 10pt inner leading + 6pt dot + 5pt gap + 26pt badge + 10pt gap = 57pt
                    .padding(.leading, 57)
                    .padding(.trailing, 10)
                    .padding(.bottom, 10)
            }
        }
        .background(rowBackground, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(
                    isSelected ? Color.accentColor.opacity(colorScheme == .dark ? 0.35 : 0.25) : Color.clear,
                    lineWidth: 0.75
                )
        )
        .padding(.horizontal, 4)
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
            return Color.accentColor.opacity(colorScheme == .dark ? 0.14 : 0.10)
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

        HStack(spacing: 6) {
            if !tokens.isEmpty {
                Text(tokens.joined(separator: " · "))
                    .font(.callout.monospacedDigit())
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

    // MARK: - Content-Layer Hover / Selection Quick Triage Pill (Zero Glass-in-Content)

    private func quickActionCluster(lang: AppLanguage) -> some View {
        let increased = (contrast == .increased)

        return HStack(spacing: 1) {
            if notification.unread && !isExpanded {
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
        .background(Color(nsColor: .controlBackgroundColor), in: Capsule())
        .overlay(
            Capsule()
                .strokeBorder(
                    increased
                        ? Color.primary.opacity(0.42)
                        : Color(nsColor: .separatorColor).opacity(0.75),
                    lineWidth: increased ? 1 : 0.5
                )
        )
        .shadow(
            color: Color.black.opacity(colorScheme == .dark ? 0.28 : 0.08),
            radius: 2.5,
            x: 0,
            y: 1
        )
    }

    // MARK: - On-Demand Inline Detail Tray

    private func expandedDetailTray(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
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
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                    }

                    Button {
                        Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Label(L10n.t("action.read", language: lang), systemImage: "envelope.open")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }

                Spacer(minLength: 4)

                if account?.capabilities.unsubscribeThread == true {
                    Button {
                        Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                    } label: {
                        Image(systemName: "bell.slash")
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .help(L10n.t("action.unsubscribe", language: lang))
                    .accessibilityLabel(L10n.t("action.unsubscribe", language: lang))
                }

                Button {
                    Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
                } label: {
                    Image(systemName: "link")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .help(L10n.t("action.copy_link", language: lang))
                .accessibilityLabel(L10n.t("action.copy_link", language: lang))

                Button {
                    onToggleExpand()
                } label: {
                    Image(systemName: "chevron.up")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .help(L10n.t("action.hide_details", language: lang))
                .accessibilityLabel(L10n.t("action.hide_details", language: lang))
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
    }
}
