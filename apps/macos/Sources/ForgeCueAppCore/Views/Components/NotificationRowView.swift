import ForgeCueFFI
import SwiftUI

/// HIG-compliant macOS notification row shared by the Menu Bar Popover and Main Window.
///
/// Key Apple HIG guarantees (`accessibility.md`, `typography.md`, `pointing-devices.md`, `context-menus.md`):
/// - Typography strictly >= 10 pt (13 pt `.body` title, 11 pt `.subheadline` metadata).
/// - Unread status conveyed via 3 redundant signals: leading accent dot + semibold weight + VoiceOver value.
/// - Zero hover-only trapped actions: every action is reachable via Context Menu, Trackpad Swipe Actions,
///   Keyboard Shortcuts / Menu Bar, and (in Popover mode) an explicit inline expandable detail tray.
public struct NotificationRowView: View {
    let store: AppStore
    let notification: FfiNotification
    let account: FfiAccount?
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool
    let isCompactPopover: Bool
    let isExpanded: Bool
    let onToggleExpand: (() -> Void)?

    public init(
        store: AppStore,
        notification: FfiNotification,
        account: FfiAccount?,
        actionFailure: FfiActionFailure?,
        showInlineRepo: Bool,
        isCompactPopover: Bool,
        isExpanded: Bool = false,
        onToggleExpand: (() -> Void)? = nil
    ) {
        self.store = store
        self.notification = notification
        self.account = account
        self.actionFailure = actionFailure
        self.showInlineRepo = showInlineRepo
        self.isCompactPopover = isCompactPopover
        self.isExpanded = isExpanded
        self.onToggleExpand = onToggleExpand
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let monochrome = !store.config.ui.showStatusIconColors

        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .top, spacing: 8) {
                // Unread indicator dot aligned to first line of title (Apple Mail convention)
                Circle()
                    .fill(notification.unread ? Color.accentColor : Color.clear)
                    .frame(width: 7, height: 7)
                    .padding(.top, 5)
                    .accessibilityHidden(true)

                // Distinct SF Symbol shape + semantic color for subject type/state
                Image(systemName: PresentationMapping.subjectSymbol(
                    subjectType: notification.subjectType,
                    state: notification.state
                ))
                .font(.system(size: 14, weight: .semibold))
                .foregroundStyle(PresentationMapping.subjectColor(
                    subjectType: notification.subjectType,
                    state: notification.state,
                    monochrome: monochrome
                ))
                .frame(width: 18, height: 18)
                .padding(.top, 1)
                .accessibilityLabel(L10n.subjectTypeLabel(notification.subjectType, language: lang))

                VStack(alignment: .leading, spacing: 3) {
                    if showInlineRepo {
                        Text(notification.repoFullName)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }

                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(PresentationMapping.formattedTitle(
                            notification.title,
                            baseFont: notification.unread ? .body.weight(.semibold) : .body
                        ))
                        .foregroundStyle(notification.unread ? .primary : .secondary)
                        .lineLimit(store.config.ui.wrapNotificationTitle ? nil : 2)
                        .multilineTextAlignment(.leading)

                        Spacer(minLength: 4)

                        Text(PresentationMapping.relativeTime(fromIso: notification.updatedAtIso, language: lang))
                            .font(.subheadline.monospacedDigit())
                            .foregroundStyle(.tertiary)
                            .fixedSize()
                    }

                    HStack(spacing: 5) {
                        if store.config.ui.showNumber, let ident = notification.identifier {
                            Text(ident)
                                .font(.subheadline.monospacedDigit())
                                .foregroundStyle(.secondary)
                            Text("·")
                                .font(.subheadline)
                                .foregroundStyle(.tertiary)
                        }
                        if let actor = notification.actorLogin {
                            Text("@\(actor)")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                            Text("·")
                                .font(.subheadline)
                                .foregroundStyle(.tertiary)
                        }
                        Text(L10n.reasonTitle(notification.reason, language: lang))
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }

                    if store.config.ui.showPills && store.config.settings.detailedNotifications {
                        MetadataBadgesView(notification: notification, language: lang)
                            .padding(.top, 2)
                    }

                    if let failure = actionFailure {
                        Label(
                            L10n.errorDescription(failure.error.kind, language: lang),
                            systemImage: "exclamationmark.circle.fill"
                        )
                        .font(.caption)
                        .foregroundStyle(.red)
                        .padding(.top, 2)
                    }
                }

                // In Popover mode, provide an explicit >= 24x24 pt disclosure button for inline triage & details
                if isCompactPopover, let onToggleExpand {
                    Button(action: onToggleExpand) {
                        Image(systemName: isExpanded ? "chevron.up" : "chevron.down")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.secondary)
                            .frame(width: 24, height: 24)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.borderless)
                    .help(L10n.t(isExpanded ? "action.hide_details" : "action.show_details", language: lang))
                    .accessibilityLabel(L10n.t(isExpanded ? "action.hide_details" : "action.show_details", language: lang))
                }
            }

            if isCompactPopover && isExpanded {
                expandedPopoverTray(lang: lang)
                    .padding(.leading, 33)
                    .padding(.top, 2)
            }
        }
        .padding(.vertical, 4)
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
            // Context menus hide unavailable items rather than dimming them (`context-menus.md › Best practices`)
            Button {
                Task { await store.openNotification(accountId: notification.accountId, notificationId: notification.id) }
            } label: {
                Label(L10n.t("action.open_in_browser", language: lang), systemImage: "safari")
            }

            Button {
                Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
            } label: {
                Label(L10n.t("action.copy_link", language: lang), systemImage: "doc.on.doc")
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

    @ViewBuilder
    private func expandedPopoverTray(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if !notification.labels.isEmpty {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 5) {
                        ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                            HStack(spacing: 4) {
                                Circle()
                                    .fill(PresentationMapping.labelSwatchColor(label.colorHex))
                                    .frame(width: 7, height: 7)
                                Text(label.name)
                                    .font(.caption)
                            }
                            .padding(.horizontal, 7)
                            .padding(.vertical, 2)
                            .background(Color(nsColor: .controlBackgroundColor), in: Capsule())
                            .overlay(Capsule().strokeBorder(Color(nsColor: .separatorColor), lineWidth: 0.5))
                        }
                    }
                }
            }

            if !notification.reactions.isEmpty {
                HStack(spacing: 6) {
                    ForEach(Array(notification.reactions.enumerated()), id: \.offset) { _, rx in
                        Text("\(PresentationMapping.reactionEmoji(for: rx.content)) \(rx.count)")
                            .font(.caption.monospacedDigit())
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(Color(nsColor: .quaternaryLabelColor).opacity(0.25), in: Capsule())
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
                    Image(systemName: "doc.on.doc")
                }
                .controlSize(.small)
                .help(L10n.t("action.copy_link", language: lang))
                .accessibilityLabel(L10n.t("action.copy_link", language: lang))
            }
        }
    }
}
