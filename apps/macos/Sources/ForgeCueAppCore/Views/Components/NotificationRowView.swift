import ForgeCueFFI
import SwiftUI

/// Apple Mail-caliber macOS notification row shared by the Main Window and Menu Bar window.
///
/// Honors `04_mail_welcome`, `22_mail_switch-to-mail`, `accessibility.md`, `typography.md`,
/// and `pointing-devices.md`:
/// - Crisp editorial 3-line hierarchy: zero noisy avatar circles or grey badge soup.
/// - Clean `SF Mono` inline code spans without rectangular background boxes.
/// - Unread status conveyed via 3 redundant signals: leading accent dot + semibold weight + VoiceOver value.
/// - Zero hover-only trapped actions: reachable via Context Menu, Trackpad Swipe Actions,
///   Window Toolbar / Menu Bar, and (in Menu Bar mode) an explicit inline expandable tray.
public struct NotificationRowView: View {
    let store: AppStore
    let notification: FfiNotification
    let account: FfiAccount?
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool
    let isCompactPopover: Bool
    let isSelected: Bool
    let isExpanded: Bool
    let onToggleExpand: (() -> Void)?

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(
        store: AppStore,
        notification: FfiNotification,
        account: FfiAccount?,
        actionFailure: FfiActionFailure?,
        showInlineRepo: Bool,
        isCompactPopover: Bool,
        isSelected: Bool = false,
        isExpanded: Bool = false,
        onToggleExpand: (() -> Void)? = nil
    ) {
        self.store = store
        self.notification = notification
        self.account = account
        self.actionFailure = actionFailure
        self.showInlineRepo = showInlineRepo
        self.isCompactPopover = isCompactPopover
        self.isSelected = isSelected
        self.isExpanded = isExpanded
        self.onToggleExpand = onToggleExpand
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let monochrome = !store.config.ui.showStatusIconColors

        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .top, spacing: 8) {
                // Leading unread dot aligned to Line 1 (Apple Mail signature)
                Circle()
                    .fill(unreadDotStyle)
                    .frame(width: 7.5, height: 7.5)
                    .padding(.top, 5)
                    .accessibilityHidden(true)

                // Crisp subject type/state symbol
                Image(systemName: PresentationMapping.subjectSymbol(
                    subjectType: notification.subjectType,
                    state: notification.state
                ))
                .font(.system(size: 13.5, weight: .semibold))
                .foregroundStyle(subjectIconStyle(monochrome: monochrome))
                .frame(width: 16, height: 18)
                .padding(.top, 0.5)
                .accessibilityLabel(L10n.subjectTypeLabel(notification.subjectType, language: lang))

                VStack(alignment: .leading, spacing: 3) {
                    // Line 1: Sender / Repo eyebrow + right-aligned timestamp (Mail cadence)
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(leadingHeaderText)
                            .font(.subheadline.weight(notification.unread ? .semibold : .medium))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)

                        Spacer(minLength: 6)

                        Text(PresentationMapping.relativeTime(fromIso: notification.updatedAtIso, language: lang))
                            .font(.subheadline.monospacedDigit())
                            .foregroundStyle(.secondary)
                            .fixedSize()
                    }

                    // Line 2: Clean title with inline SF Mono code (no background boxes)
                    Text(PresentationMapping.formattedTitle(
                        notification.title,
                        baseFont: notification.unread ? .body.weight(.semibold) : .body,
                        codeFont: (notification.unread ? Font.body.weight(.semibold) : Font.body).monospaced()
                    ))
                    .foregroundStyle(notification.unread ? .primary : .secondary)
                    .lineLimit(store.config.ui.wrapNotificationTitle ? nil : 2)
                    .multilineTextAlignment(.leading)

                    // Line 3: Calm typographic metadata line (reason + compact inline signals)
                    inlineMetadataLine(lang: lang)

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

                // Menu bar popover inline disclosure chevron (>= 24x24 pt hit target)
                if isCompactPopover, let onToggleExpand {
                    Button {
                        if reduceMotion {
                            onToggleExpand()
                        } else {
                            withAnimation(.snappy(duration: 0.2)) {
                                onToggleExpand()
                            }
                        }
                    } label: {
                        Image(systemName: isExpanded ? "chevron.up" : "chevron.down")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 24, height: 24)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help(L10n.t(isExpanded ? "action.hide_details" : "action.show_details", language: lang))
                    .accessibilityLabel(L10n.t(isExpanded ? "action.hide_details" : "action.show_details", language: lang))
                }
            }

            if isCompactPopover && isExpanded {
                expandedPopoverTray(lang: lang)
                    .padding(.leading, 31)
                    .padding(.top, 3)
            }
        }
        .padding(.vertical, 6)
        .contentShape(Rectangle())
        .swipeActions(edge: .leading, allowsFullSwipe: true) {
            if notification.unread {
                if account?.capabilities.markAsDone == true {
                    Button {
                        Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Label(L10n.t("action.mark_done", language: lang), systemImage: "checkmark.circle.fill")
                    }
                    .tint(.green)
                }
                Button {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                } label: {
                    Label(L10n.t("action.mark_read", language: lang), systemImage: "checkmark")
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
                Label(L10n.t("action.open_in_browser", language: lang), systemImage: "safari")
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
                    Label(L10n.t("action.mark_read", language: lang), systemImage: "checkmark")
                }

                if account?.capabilities.markAsDone == true {
                    Button {
                        Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Label(L10n.t("action.mark_done", language: lang), systemImage: "checkmark.circle")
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
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(notification.repoFullName), \(notification.title)")
        .accessibilityValue(L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang))
    }

    // MARK: - Editorial Typography Helpers

    /// Uses `.primary` when selected so macOS `List` vibrancy renders crisp white on focused
    /// accent-blue selection AND crisp dark/light foreground on unfocused grey selection.
    private var unreadDotStyle: AnyShapeStyle {
        guard notification.unread else { return AnyShapeStyle(.clear) }
        return isSelected ? AnyShapeStyle(.primary) : AnyShapeStyle(Color.accentColor)
    }

    private func subjectIconStyle(monochrome: Bool) -> AnyShapeStyle {
        if isSelected {
            return AnyShapeStyle(.primary)
        }
        return AnyShapeStyle(PresentationMapping.subjectColor(
            subjectType: notification.subjectType,
            state: notification.state,
            monochrome: monochrome
        ))
    }

    private var leadingHeaderText: String {
        var parts: [String] = []
        if showInlineRepo {
            parts.append(notification.repoFullName)
        } else if let actor = notification.actorLogin {
            parts.append("@\(actor)")
        } else {
            parts.append(notification.repoName)
        }
        if store.config.ui.showNumber, let ident = notification.identifier {
            parts.append(ident)
        }
        return parts.joined(separator: "  ")
    }

    @ViewBuilder
    private func inlineMetadataLine(lang: AppLanguage) -> some View {
        let showRich = store.config.ui.showPills && store.config.settings.detailedNotifications

        HStack(spacing: 6) {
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
                            .foregroundStyle(isSelected ? AnyShapeStyle(.primary) : AnyShapeStyle(color))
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
                        .foregroundStyle(isSelected ? AnyShapeStyle(.primary) : AnyShapeStyle(color))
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
        .font(.subheadline)
        .foregroundStyle(.secondary)
    }

    // MARK: - Inline Expandable Popover Tray (Zero Nested Popovers)

    @ViewBuilder
    private func expandedPopoverTray(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if !notification.labels.isEmpty {
                FlowLayout(spacing: 5, lineSpacing: 5) {
                    ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                        HStack(spacing: 4) {
                            Circle()
                                .fill(PresentationMapping.labelSwatchColor(label.colorHex))
                                .frame(width: 7, height: 7)
                            Text(label.name)
                                .font(.caption)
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
                    Task { await store.openNotification(accountId: notification.accountId, notificationId: notification.id) }
                } label: {
                    Label(L10n.t("action.open", language: lang), systemImage: "safari")
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)

                if notification.unread {
                    if account?.capabilities.markAsDone == true {
                        Button {
                            Task { await store.markAsDone(accountId: notification.accountId, ids: [notification.id]) }
                        } label: {
                            Label(L10n.t("action.done", language: lang), systemImage: "checkmark.circle")
                        }
                        .controlSize(.small)
                    }

                    Button {
                        Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                    } label: {
                        Label(L10n.t("action.read", language: lang), systemImage: "checkmark")
                    }
                    .controlSize(.small)
                }

                Spacer(minLength: 4)

                if account?.capabilities.unsubscribeThread == true {
                    Button {
                        Task { await store.unsubscribe(accountId: notification.accountId, notificationId: notification.id) }
                    } label: {
                        Image(systemName: "bell.slash")
                            .frame(width: 22, height: 20)
                    }
                    .controlSize(.small)
                    .help(L10n.t("action.unsubscribe", language: lang))
                    .accessibilityLabel(L10n.t("action.unsubscribe", language: lang))
                }

                Button {
                    Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
                } label: {
                    Image(systemName: "link")
                        .frame(width: 22, height: 20)
                }
                .controlSize(.small)
                .help(L10n.t("action.copy_link", language: lang))
                .accessibilityLabel(L10n.t("action.copy_link", language: lang))
            }
        }
        .padding(.bottom, 2)
    }
}
