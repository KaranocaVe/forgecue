import AppKit
import ForgeCueFFI
import SwiftUI

/// Concentric macOS 26/27 Menu Bar notification row rendered inside a `16pt` `InsetSurfaceCard`.
///
/// Dynamic HIG invariants:
/// - Hover/selected quick actions swap into the header trailing slot instead of overlaying metadata.
/// - Real `Button` with `TactilePressButtonStyle` (proper press state, syncs `popoverSelectedKey`).
/// - Distinct focused vs unfocused selection contrast (`focus-and-selection.md`).
/// - Semantic typography, single composed VoiceOver element + named `.accessibilityAction(named:)`,
///   `.draggable` support, `ShareLink` in context menu, and destructive actions grouped at bottom.
public struct MenuBarNotificationCardRow: View {
    let store: AppStore
    let notification: FfiNotification
    let account: FfiAccount?
    let actionFailure: FfiActionFailure?
    let showInlineRepo: Bool
    let isSelected: Bool
    let isListFocused: Bool
    let isExpanded: Bool
    let onSelect: () -> Void
    let onToggleExpand: () -> Void
    let onOpen: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState
    @Environment(\.undoManager) private var undoManager

    public init(
        store: AppStore,
        notification: FfiNotification,
        account: FfiAccount?,
        actionFailure: FfiActionFailure?,
        showInlineRepo: Bool,
        isSelected: Bool,
        isListFocused: Bool = true,
        isExpanded: Bool,
        onSelect: @escaping () -> Void = {},
        onToggleExpand: @escaping () -> Void,
        onOpen: @escaping () -> Void
    ) {
        self.store = store
        self.notification = notification
        self.account = account
        self.actionFailure = actionFailure
        self.showInlineRepo = showInlineRepo
        self.isSelected = isSelected
        self.isListFocused = isListFocused
        self.isExpanded = isExpanded
        self.onSelect = onSelect
        self.onToggleExpand = onToggleExpand
        self.onOpen = onOpen
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let monochrome = !store.config.ui.showStatusIconColors
        let showQuickActions = (isHovered || isSelected) && !isExpanded
        let isFocusedSelected = isSelected && isListFocused && controlActiveState == .key
        // Never paint an expanded detail tray solid accent blue (would hide the prominent Open button
        // and destroy contrast on secondary tray controls); use solid accent fill strictly on collapsed rows.
        let isProminentFill = isFocusedSelected && !isExpanded
        let isInFlight = store.inFlightNotificationKeys.contains(notification.compositeKey)
        let transferItem = NotificationTransferItem(notification: notification)
        let rowShape = RoundedRectangle(cornerRadius: 12, style: .continuous)

        VStack(alignment: .leading, spacing: 0) {
            // Main clickable body (tactile press state + syncs selection + opens).
            // Timestamp stays in layout (faded when quick actions appear in trailing overlay) so
            // hovering NEVER shrinks title width or triggers vertical reflow jumps.
            Button {
                onSelect()
                onOpen()
            } label: {
                HStack(alignment: .top, spacing: 10) {
                    HStack(spacing: 5) {
                        Circle()
                            .fill(unreadDotColor(isFocusedSelected: isProminentFill))
                            .frame(width: 6, height: 6)
                            .accessibilityHidden(true)

                        SubjectIconBadge(
                            subjectType: notification.subjectType,
                            state: notification.state,
                            unread: notification.unread,
                            monochrome: monochrome,
                            size: 28
                        )
                        .environment(\.backgroundProminence, isProminentFill ? .increased : .standard)
                        .accessibilityHidden(true)
                    }
                    .padding(.top, 1)

                    VStack(alignment: .leading, spacing: 3.5) {
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text(PresentationMapping.formattedTitle(
                                notification.title,
                                baseFont: .body.weight(notification.unread ? .semibold : .regular),
                                codeFont: .callout.weight(notification.unread ? .semibold : .regular).monospaced()
                            ))
                            .foregroundStyle(primaryTextStyle(isFocusedSelected: isProminentFill))
                            .lineSpacing(1.5)
                            .lineLimit(store.config.ui.wrapNotificationTitle ? nil : 2)
                            .multilineTextAlignment(.leading)
                            .frame(maxWidth: .infinity, alignment: .leading)

                            if isInFlight {
                                ProgressView()
                                    .controlSize(.mini)
                            } else {
                                Text(PresentationMapping.compactRelativeTime(
                                    fromEpochMs: notification.updatedAtEpochMs,
                                    language: lang,
                                    now: store.relativeClockDate
                                ))
                                .font(.subheadline.monospacedDigit())
                                .foregroundStyle(secondaryTextStyle(isFocusedSelected: isProminentFill))
                                .fixedSize()
                                .opacity(showQuickActions ? 0 : 1)
                            }
                        }

                        metadataLine(lang: lang, isFocusedSelected: isProminentFill)
                            .frame(maxWidth: .infinity, alignment: .leading)

                        if let failure = actionFailure {
                            Label(
                                L10n.errorDescription(failure.error.kind, language: lang),
                                systemImage: "exclamationmark.circle.fill"
                            )
                            .font(.caption)
                            .foregroundStyle(isProminentFill ? Color(nsColor: .alternateSelectedControlTextColor) : Color.red)
                            .padding(.top, 1)
                        }
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(TactilePressButtonStyle())
            .disabled(isInFlight)
            .padding(.horizontal, 10)
            .padding(.vertical, 10)
            .overlay(alignment: .topTrailing) {
                if showQuickActions && !isInFlight {
                    quickActionCluster(lang: lang, isFocusedSelected: isProminentFill)
                        .padding(.top, 7)
                        .padding(.trailing, 8)
                }
            }

            if isExpanded {
                expandedDetailTray(lang: lang, isFocusedSelected: false)
                    .padding(.leading, 14)
                    .padding(.trailing, 12)
                    .padding(.bottom, 10)
            }
        }
        .opacity(isInFlight ? 0.65 : 1.0)
        .background(
            rowBackground(isProminentFill: isProminentFill, isFocusedExpanded: isFocusedSelected && isExpanded),
            in: rowShape
        )
        .clipShape(rowShape)
        .overlay {
            if isFocusedSelected && isExpanded {
                rowShape.strokeBorder(Color.accentColor.opacity(0.65), lineWidth: 1)
            }
        }
        .padding(.horizontal, 4)
        .padding(.vertical, 2)
        .draggable(transferItem)
        .onHover { hovering in
            isHovered = hovering
        }
        .onChange(of: controlActiveState) { _, state in
            if state != .key { isHovered = false }
        }
        .onDisappear { isHovered = false }
        .contextMenu {
            notificationContextMenu(lang: lang, transferItem: transferItem)
        }
        .accessibilityElement(children: isExpanded ? .contain : .ignore)
        .accessibilityLabel(composedAccessibilityLabel(lang: lang))
        .accessibilityValue(
            isExpanded
                ? "\(L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang)), \(L10n.t("a11y.expanded", language: lang))"
                : L10n.t(notification.unread ? "a11y.unread" : "a11y.read", language: lang)
        )
        .accessibilityAction {
            onSelect()
            onOpen()
        }
        .accessibilityAction(named: Text(L10n.t(isExpanded ? "action.hide_details" : "action.inspect", language: lang))) {
            onToggleExpand()
        }
        .accessibilityAction(named: Text(L10n.t("action.copy_link", language: lang))) {
            Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
        }
        .modifier(RowOptionalAccessibilityActions(
            store: store,
            notification: notification,
            account: account,
            host: .menuBarPopover,
            undoManager: undoManager,
            language: lang
        ))
    }

    // MARK: - Focused vs Unfocused Selection Contrast (`focus-and-selection.md`)

    private func rowBackground(isProminentFill: Bool, isFocusedExpanded: Bool) -> Color {
        if isProminentFill {
            return Color.accentColor
        }
        if isFocusedExpanded {
            return Color.accentColor.opacity(colorScheme == .dark ? 0.16 : 0.09)
        }
        if isSelected {
            return Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.08)
        }
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.08 : 0.045)
        }
        return .clear
    }

    private func unreadDotColor(isFocusedSelected: Bool) -> Color {
        guard notification.unread else { return .clear }
        return isFocusedSelected ? Color(nsColor: .alternateSelectedControlTextColor) : Color.accentColor
    }

    private func primaryTextStyle(isFocusedSelected: Bool) -> Color {
        if isFocusedSelected {
            let fg = Color(nsColor: .alternateSelectedControlTextColor)
            return notification.unread ? fg : fg.opacity(0.84)
        }
        return notification.unread ? .primary : .secondary
    }

    private func secondaryTextStyle(isFocusedSelected: Bool) -> Color {
        if isFocusedSelected {
            return Color(nsColor: .alternateSelectedControlTextColor).opacity(0.86)
        }
        return isSelected ? Color.primary.opacity(0.84) : Color.secondary
    }

    private func composedAccessibilityLabel(lang: AppLanguage) -> String {
        var parts: [String] = [
            notification.title,
            L10n.subjectTypeLabel(notification.subjectType, language: lang),
            PresentationMapping.displayContainerName(for: notification),
        ]
        if let actor = formattedActor {
            parts.append(actor)
        }
        parts.append(L10n.reasonTitle(notification.reason, language: lang))
        parts.append(PresentationMapping.relativeTime(fromEpochMs: notification.updatedAtEpochMs, language: lang))
        return parts.joined(separator: ", ")
    }

    // MARK: - Pure SF Pro Structured Metadata (Deterministic 1–2 Lines)

    private var hasRichSignals: Bool {
        let showRich = store.config.ui.showPills && (store.config.settings.detailedNotifications || notification.enriched)
        guard showRich else { return false }
        return (notification.checksStatus != nil && notification.checksTotal > 0)
            || notification.reviewDecision != nil
            || (notification.commentCount ?? 0) > 0
    }

    private var formattedActor: String? {
        guard let label = notification.displayActorLabel?.trimmingCharacters(in: .whitespacesAndNewlines),
              !label.isEmpty
        else { return nil }
        return label
    }

    @ViewBuilder
    private func metadataLine(lang: AppLanguage, isFocusedSelected: Bool) -> some View {
        let dotColor = secondaryTextStyle(isFocusedSelected: isFocusedSelected).opacity(0.75)

        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 4) {
                primaryMetadataTokens(lang: lang, dotColor: dotColor, isFocusedSelected: isFocusedSelected)
            }
            if hasRichSignals {
                HStack(spacing: 4) {
                    richSignalTokens(lang: lang, dotColor: dotColor, isFocusedSelected: isFocusedSelected)
                }
            }
        }
    }

    @ViewBuilder
    private func primaryMetadataTokens(lang: AppLanguage, dotColor: Color, isFocusedSelected: Bool) -> some View {
        let textStyle = secondaryTextStyle(isFocusedSelected: isFocusedSelected)

        if notification.urgency == "urgent" || notification.urgency == "high" {
            PopoverUrgencyBadge(
                urgency: notification.urgency,
                language: lang,
                isFocusedSelected: isFocusedSelected
            )
            .fixedSize()
            Text("·").font(.callout).foregroundStyle(dotColor).fixedSize().accessibilityHidden(true)
        }

        if showInlineRepo {
            Text(PresentationMapping.displayContainerName(for: notification))
                .font(.callout)
                .foregroundStyle(textStyle)
                .lineLimit(1)
                .truncationMode(.tail)
                .layoutPriority(1)
            Text("·").font(.callout).foregroundStyle(dotColor).fixedSize().accessibilityHidden(true)
        }

        if store.config.ui.showNumber, let ident = notification.identifier, !ident.isEmpty {
            Text(ident)
                .font(.callout.monospacedDigit())
                .foregroundStyle(textStyle)
                .fixedSize()
            Text("·").font(.callout).foregroundStyle(dotColor).fixedSize().accessibilityHidden(true)
        }

        if let actor = formattedActor {
            Text(actor)
                .font(.callout)
                .foregroundStyle(textStyle)
                .lineLimit(1)
                .truncationMode(.tail)
                .layoutPriority(1)
            Text("·").font(.callout).foregroundStyle(dotColor).fixedSize().accessibilityHidden(true)
        }

        Text(L10n.reasonTitle(notification.reason, language: lang))
            .font(.callout)
            .foregroundStyle(textStyle)
            .lineLimit(1)
            .truncationMode(.tail)
            .layoutPriority(2)
    }

    @ViewBuilder
    private func richSignalTokens(lang: AppLanguage, dotColor: Color, isFocusedSelected: Bool) -> some View {
        let hasChecks = (notification.checksStatus != nil && notification.checksTotal > 0)
        let hasReview = (notification.reviewDecision != nil)
        let prominentFg = Color(nsColor: .alternateSelectedControlTextColor)

        if let checkStatus = notification.checksStatus, notification.checksTotal > 0 {
            let (sym, color): (String, Color) = switch checkStatus {
            case "success": ("checkmark.circle.fill", .green)
            case "failure": ("xmark.circle.fill", .red)
            default: ("clock.fill", .orange)
            }
            HStack(spacing: 2.5) {
                Image(systemName: sym)
                    .foregroundStyle(isFocusedSelected ? prominentFg : color)
                Text("\(notification.checksPassed)/\(notification.checksTotal)")
                    .monospacedDigit()
            }
            .font(.caption)
            .foregroundStyle(secondaryTextStyle(isFocusedSelected: isFocusedSelected))
            .fixedSize()
        }

        if let decision = notification.reviewDecision {
            let (sym, color): (String, Color) = switch decision {
            case "approved": ("checkmark.seal.fill", .green)
            case "changes_requested": ("exclamationmark.bubble.fill", .red)
            default: ("eye.fill", .orange)
            }
            if hasChecks {
                Text("·").font(.callout).foregroundStyle(dotColor).fixedSize().accessibilityHidden(true)
            }
            Image(systemName: sym)
                .font(.caption)
                .foregroundStyle(isFocusedSelected ? prominentFg : color)
                .fixedSize()
        }

        if let comments = notification.commentCount, comments > 0 {
            if hasChecks || hasReview {
                Text("·").font(.callout).foregroundStyle(dotColor).fixedSize().accessibilityHidden(true)
            }
            HStack(spacing: 2.5) {
                Image(systemName: "bubble.right")
                Text("\(comments)")
                    .monospacedDigit()
            }
            .font(.caption)
            .foregroundStyle(secondaryTextStyle(isFocusedSelected: isFocusedSelected))
            .fixedSize()
        }
    }

    // MARK: - Non-Overlapping Quick Triage Actions (Crisp Opaque Floating Capsule, Zero Reflow)

    private func quickActionCluster(lang: AppLanguage, isFocusedSelected: Bool) -> some View {
        let increased = (contrast == .increased)
        let isDestructive = PresentationMapping.isDestructiveDone(account)
        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)
        let iconTint: Color? = isFocusedSelected ? Color(nsColor: .alternateSelectedControlTextColor) : nil
        let pillFill: Color = isFocusedSelected
            ? Color.accentColor.mix(with: .black, by: 0.16)
            : Color(nsColor: .controlBackgroundColor)

        return HStack(spacing: 2) {
            if !isDestructive && canDone {
                CompactHoverIconButton(
                    systemImage: L10n.doneActionSymbol(capabilities: account?.capabilities),
                    helpText: L10n.doneActionTooltip(capabilities: account?.capabilities, language: lang),
                    accessibilityLabel: L10n.doneActionLabel(capabilities: account?.capabilities, language: lang),
                    symbolWeight: .semibold,
                    tint: iconTint
                ) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title,
                        host: .menuBarPopover,
                        undoManager: undoManager
                    )
                }
            }

            if notification.unread {
                CompactHoverIconButton(
                    systemImage: "envelope.open",
                    helpText: L10n.t("tooltip.mark_read", language: lang),
                    accessibilityLabel: L10n.t("action.mark_read", language: lang),
                    tint: iconTint
                ) {
                    Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
                }
            }

            CompactHoverIconButton(
                systemImage: "info.circle",
                helpText: L10n.t("tooltip.inspect_notification", language: lang),
                accessibilityLabel: L10n.t("action.inspect", language: lang),
                tint: iconTint
            ) {
                onToggleExpand()
            }
        }
        .padding(.horizontal, 3)
        .padding(.vertical, 2)
        .background(pillFill, in: Capsule())
        .overlay {
            if increased && !isFocusedSelected {
                Capsule().strokeBorder(Color.primary.opacity(0.45), lineWidth: 1)
            } else if !isFocusedSelected {
                Capsule().strokeBorder(
                    colorScheme == .dark ? Color.white.opacity(0.16) : Color.primary.opacity(0.10),
                    lineWidth: 0.5
                )
            }
        }
        .shadow(
            color: Color.black.opacity(colorScheme == .dark ? 0.36 : 0.14),
            radius: 4,
            x: 0,
            y: 1
        )
        .fixedSize()
    }

    // MARK: - Calendar-Style Soft Capsule Inline Detail Tray

    private func expandedDetailTray(lang: AppLanguage, isFocusedSelected: Bool) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if let excerpt = notification.excerpt?.trimmingCharacters(in: .whitespacesAndNewlines),
               !excerpt.isEmpty
            {
                Text(PresentationMapping.formattedTitle(
                    excerpt,
                    baseFont: .callout,
                    codeFont: .callout.monospaced()
                ))
                .foregroundStyle(secondaryTextStyle(isFocusedSelected: isFocusedSelected))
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
                                .accessibilityHidden(true)
                            Text(label.name)
                                .font(.caption.weight(.medium))
                                .foregroundStyle(primaryTextStyle(isFocusedSelected: isFocusedSelected))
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
                        Text("\(rx.emoji) \(rx.count)")
                            .font(.caption.monospacedDigit())
                            .padding(.horizontal, 8)
                            .padding(.vertical, 3)
                            .background(
                                Color.primary.opacity(colorScheme == .dark ? 0.11 : 0.06),
                                in: Capsule()
                            )
                            .accessibilityLabel("\(rx.content), \(rx.count)")
                    }
                }
            }

            let isDestructive = PresentationMapping.isDestructiveDone(account)
            let canDone = PresentationMapping.canMarkAsDone(notification, account: account)

            FlowLayout(spacing: 6, lineSpacing: 6) {
                AppleCapsuleActionButton(prominent: true, compact: true) {
                    onOpen()
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "arrow.up.right.square")
                            .font(.caption2.weight(.semibold))
                            .accessibilityHidden(true)
                        Text(L10n.t("action.open", language: lang))
                    }
                    .fixedSize()
                }

                if !isDestructive && canDone {
                    AppleCapsuleActionButton(prominent: false, compact: true) {
                        store.requestMarkAsDone(
                            accountId: notification.accountId,
                            ids: [notification.id],
                            title: notification.title,
                            host: .menuBarPopover,
                            undoManager: undoManager
                        )
                    } label: {
                        HStack(spacing: 4) {
                            Image(systemName: L10n.doneActionSymbol(capabilities: account?.capabilities))
                                .font(.caption2.weight(.semibold))
                                .accessibilityHidden(true)
                            Text(L10n.doneActionLabel(capabilities: account?.capabilities, short: true, language: lang))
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
                                .font(.caption2.weight(.semibold))
                                .accessibilityHidden(true)
                            Text(L10n.t("action.mark_read_short", language: lang))
                        }
                        .fixedSize()
                    }
                }

                HStack(spacing: 4) {
                    if account?.capabilities.remoteResolve == true {
                        CompactHoverIconButton(
                            systemImage: "checkmark.shield",
                            helpText: L10n.t("tooltip.resolve_remote", language: lang),
                            accessibilityLabel: L10n.t("action.resolve_remote", language: lang)
                        ) {
                            store.requestResolveNotifications([notification], undoManager: undoManager)
                        }
                    }

                    if account?.capabilities.unsubscribeThread == true {
                        CompactHoverIconButton(
                            systemImage: "bell.slash",
                            helpText: L10n.t("tooltip.unsubscribe", language: lang),
                            accessibilityLabel: L10n.t("action.unsubscribe", language: lang)
                        ) {
                            store.requestUnsubscribeNotifications([notification], undoManager: undoManager)
                        }
                    }

                    CompactHoverIconButton(
                        systemImage: "link",
                        helpText: L10n.t("tooltip.copy_link", language: lang),
                        accessibilityLabel: L10n.t("action.copy_link", language: lang)
                    ) {
                        Task { await store.copyShareableLink(accountId: notification.accountId, notificationId: notification.id) }
                    }

                    CompactHoverIconButton(
                        systemImage: "chevron.up",
                        helpText: L10n.t("tooltip.hide_details", language: lang),
                        accessibilityLabel: L10n.t("action.hide_details", language: lang)
                    ) {
                        onToggleExpand()
                    }

                    if canDone && isDestructive {
                        // Separate destructive remote delete clearly (>= 8pt gap per `accessibility.md › Mobility`)
                        CompactHoverIconButton(
                            systemImage: "trash",
                            helpText: L10n.t("tooltip.delete_remote", language: lang),
                            accessibilityLabel: L10n.doneActionLabel(capabilities: account?.capabilities, language: lang),
                            tint: .red
                        ) {
                            store.requestMarkAsDone(
                                accountId: notification.accountId,
                                ids: [notification.id],
                                title: notification.title,
                                host: .menuBarPopover,
                                undoManager: undoManager
                            )
                        }
                        .padding(.leading, 6)
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.top, 2)
    }

    // MARK: - Complete Contextual Menu (Destructive Actions Grouped at End per `context-menus.md`)

    @ViewBuilder
    private func notificationContextMenu(lang: AppLanguage, transferItem: NotificationTransferItem) -> some View {
        Button {
            onSelect()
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

        if let shareUrl = transferItem.url {
            ShareLink(item: shareUrl, subject: Text(notification.title)) {
                Label(L10n.t("action.share", language: lang), systemImage: "square.and.arrow.up")
            }
        }

        let canDone = PresentationMapping.canMarkAsDone(notification, account: account)
        let isDestructive = PresentationMapping.isDestructiveDone(account)
        let canResolve = account?.capabilities.remoteResolve == true
        let canUnsubscribe = account?.capabilities.unsubscribeThread == true

        if notification.unread || (canDone && !isDestructive) || canResolve {
            Divider()
        }

        if notification.unread {
            Button {
                Task { await store.markAsRead(accountId: notification.accountId, ids: [notification.id]) }
            } label: {
                Label(L10n.t("action.mark_read", language: lang), systemImage: "envelope.open")
            }
        }

        if canDone && !isDestructive {
            Button {
                store.requestMarkAsDone(
                    accountId: notification.accountId,
                    ids: [notification.id],
                    title: notification.title,
                    host: .menuBarPopover,
                    undoManager: undoManager
                )
            } label: {
                Label(
                    L10n.doneActionLabel(capabilities: account?.capabilities, language: lang),
                    systemImage: L10n.doneActionSymbol(capabilities: account?.capabilities)
                )
            }
        }

        if canResolve {
            Button {
                store.requestResolveNotifications([notification], undoManager: undoManager)
            } label: {
                Label(L10n.t("action.resolve_remote", language: lang), systemImage: "checkmark.shield")
            }
        }

        if canUnsubscribe || (canDone && isDestructive) {
            Divider()

            if canUnsubscribe {
                Button(role: .destructive) {
                    store.requestUnsubscribeNotifications([notification], undoManager: undoManager)
                } label: {
                    Label(L10n.t("action.unsubscribe", language: lang), systemImage: "bell.slash")
                }
            }

            if canDone && isDestructive {
                Button(role: .destructive) {
                    store.requestMarkAsDone(
                        accountId: notification.accountId,
                        ids: [notification.id],
                        title: notification.title,
                        host: .menuBarPopover,
                        undoManager: undoManager
                    )
                } label: {
                    Label(
                        L10n.doneActionLabel(capabilities: account?.capabilities, language: lang),
                        systemImage: L10n.doneActionSymbol(capabilities: account?.capabilities)
                    )
                }
            }
        }
    }
}

/// Tiny leaf view for Popover urgency pills so parent rows do not subscribe to `@Environment(\.self)`.
private struct PopoverUrgencyBadge: View {
    let urgency: String
    let language: AppLanguage
    let isFocusedSelected: Bool

    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let tint = PresentationMapping.urgencyColor(urgency)
        let prominentFg = Color(nsColor: .alternateSelectedControlTextColor)
        let fg: Color = isFocusedSelected
            ? prominentFg
            : (colorScheme == .light ? tint.mix(with: .black, by: 0.14) : tint.mix(with: .white, by: 0.28))

        HStack(spacing: 2.5) {
            Image(systemName: PresentationMapping.urgencySymbol(urgency))
                .font(.caption2.weight(.bold))
                .accessibilityHidden(true)
            Text(L10n.urgencyLabel(urgency, language: language))
                .font(.caption.weight(.semibold))
        }
        .foregroundStyle(fg)
        .padding(.horizontal, 6)
        .padding(.vertical, 1.5)
        .background(
            isFocusedSelected
                ? prominentFg.opacity(0.20)
                : tint.opacity(colorScheme == .dark ? 0.22 : 0.13),
            in: Capsule()
        )
        .overlay {
            if colorScheme == .dark && !isFocusedSelected {
                Capsule().strokeBorder(tint.opacity(0.35), lineWidth: 0.5)
            }
        }
    }
}
