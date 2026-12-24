import ForgeCueFFI
import SwiftUI

/// Pure presentation helpers mapping Core's structured domain values into SF Symbols,
/// semantic macOS colors, relative timestamps, and menu bar badge text.
public enum PresentationMapping {
    public struct MenuBarPresentation: Equatable, Sendable {
        public let symbolName: String
        public let titleText: String
        public let isActiveAccent: Bool
    }

    /// Compute menu bar icon & badge string matching Gitify's priority:
    /// Offline -> Error -> Unread/Active -> Idle.
    public static func menuBarPresentation(
        status: String,
        isOnline: Bool,
        totalCount: UInt64,
        showCount: Bool,
        useUnreadActiveIcon: Bool
    ) -> MenuBarPresentation {
        if !isOnline || status == "offline" {
            return MenuBarPresentation(symbolName: "wifi.slash", titleText: "", isActiveAccent: false)
        }
        if status == "error" {
            return MenuBarPresentation(symbolName: "exclamationmark.triangle.fill", titleText: "", isActiveAccent: false)
        }
        let title = (showCount && totalCount > 0) ? "\(totalCount)" : ""
        if totalCount > 0 && useUnreadActiveIcon {
            return MenuBarPresentation(symbolName: "bell.badge.fill", titleText: title, isActiveAccent: true)
        }
        return MenuBarPresentation(symbolName: "bell", titleText: title, isActiveAccent: false)
    }

    /// SF Symbol name for a notification's subject type & state.
    public static func subjectSymbol(subjectType: String, state: String?) -> String {
        let st = state?.lowercased()
        switch subjectType {
        case "Issue":
            switch st {
            case "closed", "completed": return "checkmark.circle.fill"
            case "notplanned", "not_planned", "duplicate": return "slash.circle"
            default: return "smallcircle.filled.circle"
            }
        case "PullRequest":
            switch st {
            case "merged": return "arrow.triangle.merge"
            case "closed": return "xmark.circle"
            case "draft": return "doc.text"
            case "mergequeue", "merge_queue": return "arrow.triangle.branch"
            default: return "arrow.triangle.pull"
            }
        case "Discussion":
            return st == "answered" ? "checkmark.bubble.fill" : "bubble.left.and.bubble.right"
        case "Release":
            return "tag.fill"
        case "Commit":
            return "point.topleft.down.to.point.bottomright.curvepath"
        case "CheckSuite":
            switch st {
            case "success": return "checkmark.seal.fill"
            case "failure": return "xmark.seal.fill"
            case "cancelled", "skipped": return "stop.circle"
            default: return "gearshape.2"
            }
        case "WorkflowRun":
            return "play.circle"
        case "AgentSessionThread":
            return "sparkles"
        case "RepositoryVulnerabilityAlert", "RepositoryDependabotAlertsThread", "RepositoryAdvisory":
            return "shield.lefthalf.filled.trianglebadge.exclamationmark"
        case "RepositoryInvitation":
            return "envelope.badge"
        case "GitLabTodo":
            return "checklist"
        case "BitbucketNotification":
            return "tray.full"
        default:
            return "bell"
        }
    }

    /// Semantic color for a notification subject (honors `showStatusIconColors` in Glass mode).
    public static func subjectColor(
        subjectType: String,
        state: String?,
        monochromeGlass: Bool
    ) -> Color {
        if monochromeGlass {
            return .secondary
        }
        let st = state?.lowercased()
        switch subjectType {
        case "Issue":
            switch st {
            case "open", "reopened": return .green
            case "completed": return .purple
            case "closed": return .red
            default: return .secondary
            }
        case "PullRequest":
            switch st {
            case "open": return .green
            case "merged": return .purple
            case "closed": return .red
            case "mergequeue", "merge_queue": return .orange
            default: return .secondary
            }
        case "Discussion":
            switch st {
            case "answered": return .green
            case "resolved": return .purple
            default: return .secondary
            }
        case "CheckSuite":
            switch st {
            case "success": return .green
            case "failure": return .red
            default: return .secondary
            }
        default:
            return .secondary
        }
    }

    public static func forgeSymbol(_ forge: String) -> String {
        switch forge.lowercased() {
        case "github": return "chevron.left.forwardslash.chevron.right"
        case "gitlab": return "flame"
        case "gitea": return "server.rack"
        case "bitbucket": return "shippingbox"
        default: return "globe"
        }
    }

    /// Parse ISO-8601 timestamp into localized relative time string (e.g., "3m ago" / "3分钟前").
    public static func relativeTime(fromIso iso: String, language: AppLanguage) -> String {
        let parser = ISO8601DateFormatter()
        parser.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        let date = parser.date(from: iso) ?? ISO8601DateFormatter().date(from: iso)
        guard let date else { return "" }
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .abbreviated
        formatter.locale = Locale(identifier: language == .simplifiedChinese ? "zh-Hans" : "en")
        return formatter.localizedString(for: date, relativeTo: Date())
    }

    /// Parse backtick `` `code` `` spans in notification titles into an `AttributedString`.
    public static func formattedTitle(_ title: String) -> AttributedString {
        var result = AttributedString()
        let parts = title.split(separator: "`", omittingEmptySubsequences: false)
        for (idx, part) in parts.enumerated() {
            var segment = AttributedString(String(part))
            if idx % 2 == 1 && idx < parts.count - 1 {
                segment.font = .system(.body, design: .monospaced)
                segment.backgroundColor = Color.primary.opacity(0.08)
            }
            result.append(segment)
        }
        return result
    }
}
