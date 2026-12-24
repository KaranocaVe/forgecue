import ForgeCueFFI
import SwiftUI

/// Rich metric pills bar (Issue Type, Parent, Sub-issues, Stacked PRs, Linked Issues,
/// Milestone, CI Checks, PR Reviews & Threads, Comments, Reactions popover, Labels & Fields popover).
public struct MetricPillsView: View {
    let notification: FfiNotification
    @State private var showReactionsPopover = false
    @State private var showLabelsPopover = false

    public init(notification: FfiNotification) {
        self.notification = notification
    }

    public var body: some View {
        HStack(spacing: 5) {
            if let issueType = notification.issueTypeName {
                pill(icon: "tag", text: issueType, tint: .secondary)
            }
            if let parentNum = notification.parentIssueNumber {
                pill(icon: "arrow.turn.left.up", text: "#\(parentNum)", tint: .secondary)
            }
            if let total = notification.subIssuesTotal, total > 0 {
                let done = notification.subIssuesCompleted ?? 0
                pill(icon: "checklist", text: "\(done)/\(total)", tint: done == total ? Color.green : Color.secondary)
            }
            if notification.isStacked, let pos = notification.stackPosition, let depth = notification.stackDepth {
                pill(icon: "square.3.layers.3d", text: "\(pos)/\(depth)", tint: .blue)
            }
            if notification.linkedIssuesCount > 0 {
                pill(icon: "link", text: "\(notification.linkedIssuesCount)", tint: .secondary)
            }
            if let milestone = notification.milestoneTitle {
                pill(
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
                pill(icon: sym, text: "\(notification.checksPassed)/\(notification.checksTotal)", tint: color)
            }
            if let decision = notification.reviewDecision {
                let (sym, color): (String, Color) = switch decision {
                case "approved": ("checkmark.seal.fill", .green)
                case "changes_requested": ("exclamationmark.bubble.fill", .red)
                default: ("eye.fill", .orange)
                }
                pill(icon: sym, text: nil, tint: color)
            }
            if let comments = notification.commentCount, comments > 0 {
                pill(icon: "bubble.right", text: "\(comments)", tint: .secondary)
            }
            if let rxCount = notification.reactionsCount, rxCount > 0 {
                Button {
                    showReactionsPopover.toggle()
                } label: {
                    pill(icon: "face.smiling", text: "\(rxCount)", tint: .secondary)
                }
                .buttonStyle(.plain)
                .popover(isPresented: $showReactionsPopover) {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(Array(notification.reactions.enumerated()), id: \.offset) { _, rx in
                            HStack {
                                Text(emoji(for: rx.content))
                                Text("\(rx.count)").font(.caption.monospacedDigit())
                            }
                        }
                    }
                    .padding(10)
                }
            }
            if !notification.labels.isEmpty || !notification.issueFields.isEmpty {
                let count = Int(notification.labelCount ?? UInt32(notification.labels.count)) + notification.issueFields.count
                Button {
                    showLabelsPopover.toggle()
                } label: {
                    pill(icon: "bookmark", text: "\(count)", tint: .secondary)
                }
                .buttonStyle(.plain)
                .popover(isPresented: $showLabelsPopover) {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(Array(notification.labels.enumerated()), id: \.offset) { _, label in
                            HStack(spacing: 6) {
                                Circle()
                                    .fill(hexColor(label.colorHex))
                                    .frame(width: 8, height: 8)
                                Text(label.name).font(.caption)
                            }
                        }
                        ForEach(Array(notification.issueFields.enumerated()), id: \.offset) { _, field in
                            HStack(spacing: 4) {
                                Text("\(field.name):").font(.caption.bold()).foregroundStyle(.secondary)
                                Text(field.value).font(.caption)
                            }
                        }
                    }
                    .padding(10)
                }
            }
        }
    }

    private func pill(icon: String, text: String?, tint: Color) -> some View {
        HStack(spacing: 3) {
            Image(systemName: icon)
                .font(.system(size: 9.5, weight: .medium))
            if let text, !text.isEmpty {
                Text(text)
                    .font(.system(size: 10, weight: .medium))
                    .lineLimit(1)
            }
        }
        .foregroundStyle(tint)
        .padding(.horizontal, 5)
        .padding(.vertical, 2)
        .background(tint.opacity(0.12), in: Capsule())
    }

    private func emoji(for content: String) -> String {
        switch content.lowercased() {
        case "thumbsup", "thumbs_up": return "👍"
        case "thumbsdown", "thumbs_down": return "👎"
        case "laugh": return "😄"
        case "hooray": return "🎉"
        case "confused": return "😕"
        case "heart": return "❤️"
        case "rocket": return "🚀"
        case "eyes": return "👀"
        default: return "✨"
        }
    }

    private func hexColor(_ hex: String) -> Color {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        guard cleaned.count == 6, let val = UInt64(cleaned, radix: 16) else { return .accentColor }
        let r = Double((val >> 16) & 0xFF) / 255.0
        let g = Double((val >> 8) & 0xFF) / 255.0
        let b = Double(val & 0xFF) / 255.0
        return Color(red: r, green: g, blue: b)
    }
}
