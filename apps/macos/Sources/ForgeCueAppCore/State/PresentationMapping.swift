import AppKit
import ForgeCueFFI
import SwiftUI

/// Bounded in-memory avatar cache backed by `NSCache` with in-flight request deduplication
/// so scrolling notification lists never repeatedly downloads or decodes actor avatars.
@MainActor
public final class AvatarImageCache {
    public static let shared = AvatarImageCache()

    private let cache: NSCache<NSURL, NSImage> = {
        let c = NSCache<NSURL, NSImage>()
        c.countLimit = 200
        c.totalCostLimit = 16 * 1024 * 1024
        return c
    }()
    private var inFlight: [URL: Task<NSImage?, Never>] = [:]
    private static let maxAvatarBytes = 2 * 1024 * 1024

    public func cachedImage(for url: URL) -> NSImage? {
        cache.object(forKey: url as NSURL)
    }

    public func loadImage(for url: URL) async -> NSImage? {
        if let hit = cache.object(forKey: url as NSURL) {
            return hit
        }
        if let existing = inFlight[url] {
            return await existing.value
        }

        let task = Task<NSImage?, Never> {
            var req = URLRequest(url: url, cachePolicy: .returnCacheDataElseLoad, timeoutInterval: 10)
            req.httpShouldHandleCookies = false
            guard let (data, resp) = try? await URLSession.shared.data(for: req),
                  let http = resp as? HTTPURLResponse,
                  (200..<300).contains(http.statusCode),
                  data.count <= Self.maxAvatarBytes,
                  let image = NSImage(data: data)
            else {
                return nil
            }
            return image
        }
        inFlight[url] = task
        let image = await task.value
        inFlight.removeValue(forKey: url)
        if let image {
            let cost = Int(image.size.width * image.size.height * 4)
            cache.setObject(image, forKey: url as NSURL, cost: max(cost, 1))
        }
        return image
    }
}

/// Pure presentation helpers translating Core domain values into macOS SF Symbols,
/// semantic system colors, cached ICU date formatters, avatar monograms, and clean typography.
public enum PresentationMapping {
    public struct MenuBarPresentation: Equatable, Sendable {
        public let symbolName: String
        public let titleText: String
        public let hasUnreadAccent: Bool
        public let accessibilityDescription: String
    }

    // Cached MainActor ICU formatters (eliminating per-row formatter construction overhead)
    @MainActor private static var relativeFormatters: [AppLanguage: RelativeDateTimeFormatter] = [:]
    @MainActor private static var mediumDateFormatters: [AppLanguage: DateFormatter] = [:]
    @MainActor private static let isoFractionalFormatter: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()
    @MainActor private static let isoStandardFormatter = ISO8601DateFormatter()

    @MainActor
    private static func relativeFormatter(for language: AppLanguage) -> RelativeDateTimeFormatter {
        if let cached = relativeFormatters[language] {
            return cached
        }
        let formatter = RelativeDateTimeFormatter()
        formatter.unitsStyle = .abbreviated
        formatter.locale = language.locale
        relativeFormatters[language] = formatter
        return formatter
    }

    @MainActor
    private static func mediumDateFormatter(for language: AppLanguage) -> DateFormatter {
        if let cached = mediumDateFormatters[language] {
            return cached
        }
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .short
        formatter.locale = language.locale
        mediumDateFormatters[language] = formatter
        return formatter
    }

    /// Priority order matching upstream semantics:
    /// Offline > Error > Unread (Active) > Idle.
    public static func menuBarPresentation(
        status: String,
        isOnline: Bool,
        unreadCount: UInt64,
        showCount: Bool,
        useUnreadActiveIcon: Bool,
        language: AppLanguage = .english
    ) -> MenuBarPresentation {
        if !isOnline || status == "offline" {
            return MenuBarPresentation(
                symbolName: "wifi.slash",
                titleText: "",
                hasUnreadAccent: false,
                accessibilityDescription: L10n.t("menubar.a11y.offline", language: language)
            )
        }
        if status == "error" {
            return MenuBarPresentation(
                symbolName: "exclamationmark.triangle",
                titleText: "",
                hasUnreadAccent: false,
                accessibilityDescription: L10n.t("menubar.a11y.error", language: language)
            )
        }
        let title = (showCount && unreadCount > 0) ? "\(unreadCount)" : ""
        if unreadCount > 0 && useUnreadActiveIcon {
            return MenuBarPresentation(
                symbolName: "bell.badge.fill",
                titleText: title,
                hasUnreadAccent: true,
                accessibilityDescription: L10n.f("menubar.a11y.unread_count", language: language, Int(unreadCount))
            )
        }
        let desc = unreadCount > 0
            ? L10n.f("menubar.a11y.unread_count", language: language, Int(unreadCount))
            : L10n.t("menubar.a11y.idle", language: language)
        return MenuBarPresentation(
            symbolName: "bell",
            titleText: title,
            hasUnreadAccent: false,
            accessibilityDescription: desc
        )
    }

    /// Distinct SF Symbol for every Forge notification subject type and state.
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
            case "closed": return "xmark.circle.fill"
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
        case "CheckSuite", "WorkflowRun":
            switch st {
            case "success": return "checkmark.seal.fill"
            case "failure", "timed_out", "action_required": return "xmark.seal.fill"
            case "cancelled", "skipped": return "stop.circle"
            default: return subjectType == "WorkflowRun" ? "play.circle.fill" : "gearshape.2"
            }
        case "AgentSessionThread":
            return "sparkles"
        case "RepositoryVulnerabilityAlert", "RepositoryDependabotAlertsThread", "RepositoryAdvisory":
            return "shield.lefthalf.filled.trianglebadge.exclamationmark"
        case "RepositoryInvitation":
            return "envelope.badge.fill"
        case "GitLabTodo":
            return "checklist"
        case "BitbucketNotification":
            return "tray.full.fill"
        default:
            return "bell"
        }
    }

    /// Dynamic macOS system color for notification subject state.
    public static func subjectColor(
        subjectType: String,
        state: String?,
        monochrome: Bool
    ) -> Color {
        if monochrome {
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
            default: return .indigo
            }
        case "Release":
            return .blue
        case "CheckSuite", "WorkflowRun":
            switch st {
            case "success": return .green
            case "failure", "timed_out", "action_required": return .red
            case "cancelled", "skipped": return .secondary
            default: return .orange
            }
        case "AgentSessionThread":
            return .indigo
        case "RepositoryInvitation":
            return .blue
        case "RepositoryVulnerabilityAlert", "RepositoryDependabotAlertsThread", "RepositoryAdvisory":
            return .orange
        default:
            return .secondary
        }
    }

    public static func forgeSymbol(_ forge: String) -> String {
        switch forge.lowercased() {
        case "github": return "chevron.left.forwardslash.chevron.right"
        case "gitlab": return "flame.fill"
        case "gitea": return "server.rack"
        case "bitbucket": return "shippingbox.fill"
        default: return "globe"
        }
    }

    /// Semantic Apple system tint per Forge for rounded account icon badges.
    public static func forgeTint(_ forge: String) -> Color {
        switch forge.lowercased() {
        case "github": return .indigo
        case "gitlab": return .orange
        case "gitea": return .green
        case "bitbucket": return .blue
        default: return .gray
        }
    }

    public static func forgeDisplayName(_ forge: String) -> String {
        switch forge.lowercased() {
        case "github": return "GitHub"
        case "gitlab": return "GitLab"
        case "gitea": return "Gitea / Forgejo"
        case "bitbucket": return "Bitbucket Cloud"
        default: return forge.capitalized
        }
    }

    /// Clean user-facing hostname stripping redundant `http://` or `https://` prefixes.
    public static func displayHost(_ hostname: String) -> String {
        var host = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        if host.hasPrefix("https://") {
            host = String(host.dropFirst("https://".count))
        } else if host.hasPrefix("http://") {
            host = String(host.dropFirst("http://".count))
        }
        while host.hasSuffix("/") {
            host.removeLast()
        }
        return host
    }

    /// Deterministic soft semantic avatar tint derived from handle/owner name.
    public static func avatarTint(for seed: String) -> Color {
        let palette: [Color] = [.blue, .indigo, .purple, .teal, .mint, .orange, .pink, .cyan]
        var hash: UInt64 = 5381
        for byte in seed.utf8 {
            hash = ((hash << 5) &+ hash) &+ UInt64(byte)
        }
        return palette[Int(hash % UInt64(palette.count))]
    }

    /// Clean 1–2 letter monogram for circular avatar fallbacks.
    public static func initials(for name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "?" }
        let cleaned = trimmed.hasPrefix("@") ? String(trimmed.dropFirst()) : trimmed
        let parts = cleaned.split { $0 == " " || $0 == "-" || $0 == "_" || $0 == "." || $0 == "/" }
        if parts.count >= 2,
           let a = parts[0].first,
           let b = parts[1].first
        {
            return "\(a)\(b)".uppercased()
        }
        return String(cleaned.prefix(2)).uppercased()
    }

    /// Ultra-compact Linear/Apple-Mail style relative timestamp (`now`, `4m`, `8h`, `3d`, `2w`)
    /// so trailing row columns stay narrow and scannable without `"8 hr. ago"` bloat.
    public static func compactRelativeTime(fromEpochMs epochMs: Int64, language: AppLanguage, now: Date = Date()) -> String {
        let elapsed = max(0, Int(now.timeIntervalSince1970 - Double(epochMs) / 1000.0))
        let zh = (language == .simplifiedChinese)
        if elapsed < 60 { return zh ? "刚刚" : "now" }
        let mins = elapsed / 60
        if mins < 60 { return zh ? "\(mins)分" : "\(mins)m" }
        let hours = mins / 60
        if hours < 24 { return zh ? "\(hours)时" : "\(hours)h" }
        let days = hours / 24
        if days < 14 { return zh ? "\(days)天" : "\(days)d" }
        let weeks = days / 7
        if weeks < 8 { return zh ? "\(weeks)周" : "\(weeks)w" }
        let months = max(1, days / 30)
        if months < 12 { return zh ? "\(months)月" : "\(months)mo" }
        let years = max(1, days / 365)
        return zh ? "\(years)年" : "\(years)y"
    }

    /// Zero-parse localized abbreviated relative time from Rust Unix epoch milliseconds.
    @MainActor
    public static func relativeTime(fromEpochMs epochMs: Int64, language: AppLanguage) -> String {
        let date = Date(timeIntervalSince1970: Double(epochMs) / 1000.0)
        return relativeFormatter(for: language).localizedString(for: date, relativeTo: Date())
    }

    /// Zero-parse formatted medium date/time from Rust Unix epoch milliseconds.
    @MainActor
    public static func formattedDateTime(fromEpochMs epochMs: Int64, language: AppLanguage) -> String {
        let date = Date(timeIntervalSince1970: Double(epochMs) / 1000.0)
        return mediumDateFormatter(for: language).string(from: date)
    }

    /// Parse ISO-8601 timestamp using cached formatters (backwards-compatible helper).
    @MainActor
    public static func relativeTime(fromIso iso: String, language: AppLanguage) -> String {
        guard let date = isoFractionalFormatter.date(from: iso) ?? isoStandardFormatter.date(from: iso) else {
            return ""
        }
        return relativeFormatter(for: language).localizedString(for: date, relativeTo: Date())
    }

    /// Format ISO-8601 timestamp using cached formatters (backwards-compatible helper).
    @MainActor
    public static func formattedDateTime(fromIso iso: String, language: AppLanguage) -> String {
        guard let date = isoFractionalFormatter.date(from: iso) ?? isoStandardFormatter.date(from: iso) else {
            return ""
        }
        return mediumDateFormatter(for: language).string(from: date)
    }

    /// Format inline `` `code` `` spans in notification titles using clean SF Mono without background boxes.
    /// Fast-paths titles without backticks and preserves unmatched trailing backticks verbatim.
    public static func formattedTitle(
        _ title: String,
        baseFont: Font = .body,
        codeFont: Font? = nil
    ) -> AttributedString {
        if !title.contains("`") {
            var plain = AttributedString(title)
            plain.font = baseFont
            return plain
        }
        var result = AttributedString()
        let mono = codeFont ?? baseFont.monospaced()
        let parts = title.split(separator: "`", omittingEmptySubsequences: false)
        let hasUnmatchedTrailing = (parts.count % 2 == 0)
        for (idx, part) in parts.enumerated() {
            let isLast = (idx == parts.count - 1)
            let isCodeSpan = (idx % 2 == 1) && !(hasUnmatchedTrailing && isLast)
            let text = (hasUnmatchedTrailing && isLast) ? "`\(part)" : String(part)
            var segment = AttributedString(text)
            segment.font = isCodeSpan ? mono : baseFont
            result.append(segment)
        }
        return result
    }

    /// Parse a 6-character hex color from a Forge label (fallback: accent color).
    public static func labelSwatchColor(_ hex: String) -> Color {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        guard cleaned.count == 6, let val = UInt64(cleaned, radix: 16) else { return .accentColor }
        let r = Double((val >> 16) & 0xFF) / 255.0
        let g = Double((val >> 8) & 0xFF) / 255.0
        let b = Double(val & 0xFF) / 255.0
        return Color(red: r, green: g, blue: b)
    }

    public static func reactionEmoji(for content: String) -> String {
        switch content.lowercased() {
        case "thumbsup", "thumbs_up", "+1": return "👍"
        case "thumbsdown", "thumbs_down", "-1": return "👎"
        case "laugh": return "😄"
        case "hooray": return "🎉"
        case "confused": return "😕"
        case "heart": return "❤️"
        case "rocket": return "🚀"
        case "eyes": return "👀"
        default: return "✨"
        }
    }

    /// Formats a portable accelerator string (e.g. `CommandOrControl+Shift+G`) using
    /// standard macOS modifier symbol ordering (`⌃⌥⇧⌘` per `keyboards.md › Custom keyboard shortcuts`).
    public static func formattedShortcut(_ accelerator: String) -> String {
        let parts = accelerator.split(separator: "+").map(String.init)
        guard let key = parts.last, !key.isEmpty else { return accelerator }
        let mods = Set(parts.dropLast().map { $0.lowercased() })
        var out = ""
        if mods.contains("control") || mods.contains("ctrl") { out += "⌃" }
        if mods.contains("option") || mods.contains("alt") || mods.contains("opt") { out += "⌥" }
        if mods.contains("shift") { out += "⇧" }
        if mods.contains("commandorcontrol") || mods.contains("cmdorctrl") || mods.contains("command") || mods.contains("cmd") {
            out += "⌘"
        }
        return out + key.uppercased()
    }
}
