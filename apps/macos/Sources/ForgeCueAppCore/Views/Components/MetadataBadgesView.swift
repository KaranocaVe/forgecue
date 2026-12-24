import ForgeCueFFI
import SwiftUI

/// Compact inline metadata badges displayed inside notification rows when enabled.
///
/// Strictly follows Apple HIG (`typography.md`, `popovers.md`, `accessibility.md`):
/// - All labels use macOS built-in `.caption` / `.footnote` (>= 10 pt; never sub-10 pt).
/// - Never spawns nested `.popover()`s inside a popover; full labels, reactions, and
///   reviewers appear in the expandable row detail or the Main Window Inspector.
public struct MetadataBadgesView: View {
    let notification: FfiNotification
    let language: AppLanguage

    public init(notification: FfiNotification, language: AppLanguage) {
        self.notification = notification
        self.language = language
    }

    public var body: some View {
        let hasAny = hasMetadata
        if hasAny {
            HStack(spacing: 6) {
                if let issueType = notification.issueTypeName {
                    badge(icon: "tag", text: issueType, tint: .secondary)
                }
                if let parentNum = notification.parentIssueNumber {
                    badge(icon: "arrow.turn.left.up", text: "#\(parentNum)", tint: .secondary)
                }
                if let total = notification.subIssuesTotal, total > 0 {
                    let done = notification.subIssuesCompleted ?? 0
                    badge(
                        icon: "checklist",
                        text: "\(done)/\(total)",
                        tint: done == total ? .green : .secondary
                    )
                }
                if notification.isStacked,
                   let pos = notification.stackPosition,
                   let depth = notification.stackDepth
                {
                    badge(icon: "square.3.layers.3d", text: "\(pos)/\(depth)", tint: .accentColor)
                }
                if notification.linkedIssuesCount > 0 {
                    badge(icon: "link", text: "\(notification.linkedIssuesCount)", tint: .secondary)
                }
                if let milestone = notification.milestoneTitle {
                    badge(
                        icon: "signpost.right",
                        text: milestone,
                        tint: (notification.milestoneOpen ?? true) ? .green : .purple
                    )
                }
                if let checkStatus = notification.checksStatus, notification.checksTotal > 0 {
                    let (sym, color): (String, Color) = switch checkStatus {
                    case "success": ("checkmark.circle.fill", .green)
                    case "failure": ("xmark.circle.fill", .red)
                    default: ("clock.fill", .orange)
                    }
                    badge(
                        icon: sym,
                        text: "\(notification.checksPassed)/\(notification.checksTotal)",
                        tint: color
                    )
                }
                if let decision = notification.reviewDecision {
                    let (sym, color, labelKey): (String, Color, String) = switch decision {
                    case "approved": ("checkmark.seal.fill", .green, "review.approved")
                    case "changes_requested": ("exclamationmark.bubble.fill", .red, "review.changes_requested")
                    default: ("eye.fill", .orange, "review.review_required")
                    }
                    badge(icon: sym, text: nil, tint: color)
                        .accessibilityLabel(L10n.t(labelKey, language: language))
                }
                if let comments = notification.commentCount, comments > 0 {
                    badge(icon: "bubble.right", text: "\(comments)", tint: .secondary)
                }
                if let rxCount = notification.reactionsCount, rxCount > 0 {
                    badge(icon: "face.smiling", text: "\(rxCount)", tint: .secondary)
                }
                if !notification.labels.isEmpty {
                    let count = Int(notification.labelCount ?? UInt32(notification.labels.count))
                    badge(icon: "bookmark", text: "\(count)", tint: .secondary)
                }
            }
        }
    }

    private var hasMetadata: Bool {
        notification.issueTypeName != nil
            || notification.parentIssueNumber != nil
            || (notification.subIssuesTotal ?? 0) > 0
            || notification.isStacked
            || notification.linkedIssuesCount > 0
            || notification.milestoneTitle != nil
            || (notification.checksStatus != nil && notification.checksTotal > 0)
            || notification.reviewDecision != nil
            || (notification.commentCount ?? 0) > 0
            || (notification.reactionsCount ?? 0) > 0
            || !notification.labels.isEmpty
    }

    private func badge(icon: String, text: String?, tint: Color) -> some View {
        HStack(spacing: 3) {
            Image(systemName: icon)
                .font(.caption.weight(.medium))
            if let text, !text.isEmpty {
                Text(text)
                    .font(.caption.monospacedDigit())
                    .lineLimit(1)
            }
        }
        .foregroundStyle(tint)
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .background(
            Color(nsColor: .quaternaryLabelColor).opacity(0.28),
            in: Capsule()
        )
    }
}
