import AppKit
import ForgeCueFFI
import os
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
        let countDesc = L10n.plural("menubar.a11y.unread_count", count: Int(unreadCount), language: language)
        if unreadCount > 0 && useUnreadActiveIcon {
            return MenuBarPresentation(
                symbolName: "bell.badge.fill",
                titleText: title,
                hasUnreadAccent: true,
                accessibilityDescription: countDesc
            )
        }
        let desc = unreadCount > 0
            ? countDesc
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
            case "closed": return "minus.circle"
            case "draft": return "arrow.triangle.pull"
            case "mergequeue", "merge_queue": return "arrow.triangle.branch"
            default: return "arrow.triangle.pull"
            }
        case "Discussion":
            return st == "answered" ? "checkmark.bubble.fill" : "bubble.left.and.bubble.right"
        case "Release":
            return "tag.fill"
        case "Commit":
            return "circle.and.line.horizontal"
        case "CheckSuite", "WorkflowRun":
            switch st {
            case "success": return "checkmark.circle.fill"
            case "failure", "timed_out", "action_required": return "xmark.circle.fill"
            case "cancelled", "skipped": return "stop.circle.fill"
            default: return subjectType == "WorkflowRun" ? "play.circle.fill" : "clock.fill"
            }
        case "AgentSessionThread":
            return "sparkles"
        case "ChangeList":
            switch st {
            case "merged": return "arrow.triangle.merge"
            case "closed": return "minus.circle"
            default: return "arrow.triangle.branch"
            }
        case "Task":
            switch st {
            case "closed", "completed", "resolved": return "checkmark.circle.fill"
            default: return "checklist"
            }
        case "Topic":
            return "bubble.left.and.text.bubble.right"
        case "Alert":
            switch st {
            case "resolved", "closed": return "checkmark.shield.fill"
            default: return "exclamationmark.octagon.fill"
            }
        case "Message":
            return "paperplane.fill"
        case "FeedEntry":
            return "dot.radiowaves.up.forward"
        case "ProjectUpdate":
            return "flag.fill"
        case "RepositoryVulnerabilityAlert", "RepositoryDependabotAlertsThread", "RepositoryAdvisory":
            return "exclamationmark.shield.fill"
        case "RepositoryInvitation":
            return "person.badge.plus"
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
            case "open", "reopened": return .green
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
        case "ChangeList":
            switch st {
            case "merged": return .purple
            case "closed": return .red
            case "draft": return .secondary
            default: return .green
            }
        case "Task":
            switch st {
            case "completed", "resolved": return .purple
            case "closed": return .red
            default: return .blue
            }
        case "Topic":
            return .teal
        case "Alert":
            switch st {
            case "resolved", "closed": return .green
            default: return .red
            }
        case "Message":
            return .cyan
        case "FeedEntry":
            return .orange
        case "ProjectUpdate":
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
        case "gitlab": return "square.stack.3d.up"
        case "gitea": return "server.rack"
        case "bitbucket": return "cloud"
        case "bitbucket_dc": return "externaldrive.connected.to.line.below"
        case "gitee": return "flame.fill"
        case "gitcode": return "terminal.fill"
        case "huggingface": return "brain"
        case "gerrit": return "arrow.triangle.branch"
        case "linear": return "checklist"
        case "discourse": return "bubble.left.and.text.bubble.right"
        case "sentry": return "exclamationmark.octagon.fill"
        case "gotify": return "paperplane.fill"
        case "ntfy": return "antenna.radiowaves.left.and.right"
        case "feed": return "dot.radiowaves.up.forward"
        default: return "globe"
        }
    }

    /// Semantic Apple system tint per source provider for rounded account icon badges.
    public static func forgeTint(_ forge: String) -> Color {
        switch forge.lowercased() {
        case "github": return .indigo
        case "gitlab": return .orange
        case "gitea": return .green
        case "bitbucket": return .blue
        case "bitbucket_dc": return .cyan
        case "gitee": return .red
        case "gitcode": return .orange
        case "huggingface": return Color(red: 0.80, green: 0.48, blue: 0.04)
        case "gerrit": return .teal
        case "linear": return .purple
        case "discourse": return .mint
        case "sentry": return .pink
        case "gotify": return .blue
        case "ntfy": return .teal
        case "feed": return .orange
        default: return .gray
        }
    }

    public static func forgeDisplayName(_ forge: String) -> String {
        switch forge.lowercased() {
        case "github": return "GitHub"
        case "gitlab": return "GitLab"
        case "gitea": return "Gitea / Forgejo"
        case "bitbucket": return "Bitbucket Cloud"
        case "bitbucket_dc": return "Bitbucket Data Center"
        case "gitee": return "Gitee"
        case "gitcode": return "GitCode"
        case "huggingface": return "Hugging Face Hub"
        case "gerrit": return "Gerrit"
        case "linear": return "Linear"
        case "discourse": return "Discourse"
        case "sentry": return "Sentry"
        case "gotify": return "Gotify"
        case "ntfy": return "ntfy"
        case "feed": return "Atom / RSS Feed"
        default: return forge.capitalized
        }
    }

    /// SF Symbol representing the semantic kind of container (repo, project, team, forum, app, topic, feed).
    public static func containerSymbol(_ kind: String) -> String {
        switch kind.lowercased() {
        case "repository": return "folder"
        case "project": return "cube"
        case "team": return "person.2"
        case "forum": return "bubble.left.and.bubble.right"
        case "application": return "app.badge"
        case "topic": return "antenna.radiowaves.left.and.right"
        case "feed": return "dot.radiowaves.up.forward"
        default: return "folder"
        }
    }

    public static func urgencySymbol(_ urgency: String) -> String {
        switch urgency.lowercased() {
        case "urgent": return "exclamationmark.2"
        case "high": return "exclamationmark"
        case "low": return "arrow.down"
        default: return "minus"
        }
    }

    public static func urgencyColor(_ urgency: String) -> Color {
        switch urgency.lowercased() {
        case "urgent": return .red
        case "high": return .orange
        default: return .secondary
        }
    }

    private static let screenshotDemoModeLock = OSAllocatedUnfairLock(initialState: false)

    /// Enables display-only loopback hostname and container sanitization strictly during
    /// showcase screenshot runs. Always `false` in production so real self-hosted
    /// `localhost`/`127.0.0.1` services preserve their true hostnames.
    public static var isScreenshotDemoMode: Bool {
        get { screenshotDemoModeLock.withLock { $0 } }
        set { screenshotDemoModeLock.withLock { $0 = newValue } }
    }

    /// Clean user-facing hostname stripping redundant `http://` or `https://` prefixes.
    /// In opt-in screenshot demo mode, rewrites ephemeral loopback hosts to realistic domains.
    public static func displayHost(_ hostname: String, forge: String? = nil) -> String {
        var host = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        if host.hasPrefix("https://") {
            host = String(host.dropFirst("https://".count))
        } else if host.hasPrefix("http://") {
            host = String(host.dropFirst("http://".count))
        }
        while host.hasSuffix("/") {
            host.removeLast()
        }
        guard isScreenshotDemoMode, isLoopbackHost(host) else {
            return host
        }
        switch forge?.lowercased() {
        case "github": return "github.com"
        case "gitlab": return "gitlab.acme.dev"
        case "gitea": return "gitea.coffee.dev"
        case "bitbucket_dc": return "bitbucket.acme.dev"
        case "sentry": return "sentry.acme.dev"
        case "gotify": return "gotify.homelab.lan"
        case "feed": return "dispatch.dev"
        case "gerrit": return "gerrit.acme.dev"
        case "ntfy": return "ntfy.homelab.lan"
        default: return "acme.dev"
        }
    }

    /// Clean user-facing container/repository name.
    /// Outside opt-in screenshot demo mode, returns `raw` verbatim; in demo mode, strips
    /// ephemeral loopback host prefixes (e.g. `127.0.0.1/Homelab Rack` -> `Homelab Rack`).
    public static func displayContainerName(_ raw: String) -> String {
        guard isScreenshotDemoMode else { return raw }
        var value = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.hasPrefix("https://") {
            value = String(value.dropFirst("https://".count))
        } else if value.hasPrefix("http://") {
            value = String(value.dropFirst("http://".count))
        }
        guard isLoopbackHost(value), let slashIdx = value.firstIndex(of: "/") else {
            return raw
        }
        var rest = String(value[value.index(after: slashIdx)...])
        for prefix in ["gotify/", "bbdc/"] where rest.lowercased().hasPrefix(prefix) {
            rest = String(rest.dropFirst(prefix.count))
        }
        return rest.isEmpty ? raw : rest
    }

    private static func isLoopbackHost(_ stripped: String) -> Bool {
        let lower = stripped.lowercased()
        let authority = lower.split(separator: "/", maxSplits: 1).first.map(String.init) ?? lower
        return authority == "127.0.0.1"
            || authority.hasPrefix("127.0.0.1:")
            || authority == "[::1]"
            || authority.hasPrefix("[::1]:")
            || authority == "localhost"
            || authority.hasPrefix("localhost:")
    }

    /// Deterministic soft semantic avatar tint derived from handle/owner name.
    /// Optionally avoids a colliding tint (e.g. a corner forge badge) so badge and avatar stay distinct.
    public static func avatarTint(for seed: String, avoiding avoid: Color? = nil) -> Color {
        let palette: [Color] = [.blue, .indigo, .purple, .teal, .mint, .orange, .pink, .cyan]
        var hash: UInt64 = 5381
        for byte in seed.utf8 {
            hash = ((hash << 5) &+ hash) &+ UInt64(byte)
        }
        var idx = Int(hash % UInt64(palette.count))
        if let avoid, palette[idx] == avoid {
            idx = (idx + 3) % palette.count
        }
        return palette[idx]
    }

    /// Clean 1–2 letter monogram for circular avatar fallbacks.
    /// Returns `"?"` for bare IP addresses so callers never render cryptic numeric pairs like `"10"`.
    public static func initials(for name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "?" }
        let cleaned = trimmed.hasPrefix("@") ? String(trimmed.dropFirst()) : trimmed
        if isIpAddress(cleaned) {
            return "?"
        }
        let parts = cleaned.split { $0 == " " || $0 == "-" || $0 == "_" || $0 == "." || $0 == "/" }
        if parts.count >= 2,
           let a = parts[0].first,
           let b = parts[1].first
        {
            return "\(a)\(b)".uppercased()
        }
        return String(cleaned.prefix(2)).uppercased()
    }

    /// True when `value` is an IPv4 or IPv6 address (with optional brackets and `:port`).
    public static func isIpAddress(_ value: String) -> Bool {
        var host = value.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !host.isEmpty else { return false }
        if host.hasPrefix("[") {
            guard let closeIdx = host.firstIndex(of: "]") else { return false }
            host = String(host[host.index(after: host.startIndex)..<closeIdx])
        } else if let colonIdx = host.lastIndex(of: ":"),
                  host.firstIndex(of: ":") == colonIdx
        {
            // Single colon -> potential IPv4:port
            let portPart = host[host.index(after: colonIdx)...]
            if !portPart.isEmpty && portPart.allSatisfy(\.isNumber) {
                host = String(host[..<colonIdx])
            }
        }
        // IPv4: four 0..255 decimal octets
        let ipv4Parts = host.split(separator: ".", omittingEmptySubsequences: false)
        if ipv4Parts.count == 4,
           ipv4Parts.allSatisfy({ part in
               !part.isEmpty && part.allSatisfy(\.isNumber) && (Int(part).map { (0...255).contains($0) } ?? false)
           })
        {
            return true
        }
        // IPv6: contains ":" and only hex digits / colons / dots (for IPv4-mapped IPv6)
        if host.contains(":") {
            let allowed = CharacterSet(charactersIn: "0123456789abcdefABCDEF:.")
            if host.unicodeScalars.allSatisfy({ allowed.contains($0) }) {
                return true
            }
        }
        return false
    }

    /// True when `value` looks like an IP address or `localhost` host string (not a human/org name).
    public static func isIpOrHostAddress(_ value: String) -> Bool {
        let lower = value.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if lower == "localhost" || lower.hasPrefix("localhost:") {
            return true
        }
        return isIpAddress(lower)
    }

    /// Formats a notification actor handle without prepending `@` to Atom/RSS feed authors
    /// or multi-word display names containing spaces.
    public static func displayActorHandle(_ raw: String, forge: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }
        if forge.lowercased() == "feed" || trimmed.contains(" ") || trimmed.hasPrefix("@") {
            return trimmed
        }
        return "@\(trimmed)"
    }

    /// Computes WCAG 2.1 relative luminance for sRGB channels in `0...1`.
    public static func relativeLuminance(red: Double, green: Double, blue: Double) -> Double {
        func linearize(_ c: Double) -> Double {
            let clamped = max(0.0, min(1.0, c))
            return clamped <= 0.04045 ? clamped / 12.92 : pow((clamped + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * linearize(red) + 0.7152 * linearize(green) + 0.0722 * linearize(blue)
    }

    /// Computes chroma-preserving darkened sRGB channels so pure white text meets `targetContrast`
    /// (default `4.65` >= WCAG AA `4.5:1`) without turning bright orange muddy-brown or cyan slate-grey.
    public static func accessibleWhiteTextRgb(
        red: Double,
        green: Double,
        blue: Double,
        targetContrast: Double = 4.65
    ) -> (red: Double, green: Double, blue: Double) {
        let r0 = max(0.0, min(1.0, red))
        let g0 = max(0.0, min(1.0, green))
        let b0 = max(0.0, min(1.0, blue))
        let maxLuminance = (1.05 / targetContrast) - 0.05
        if relativeLuminance(red: r0, green: g0, blue: b0) <= maxLuminance {
            return (r0, g0, b0)
        }
        func transform(_ t: Double) -> (Double, Double, Double) {
            let gamma = 1.0 + 1.5 * t
            let scale = 1.0 - 0.55 * t
            return (
                pow(r0, gamma) * scale,
                pow(g0, gamma) * scale,
                pow(b0, gamma) * scale
            )
        }
        var lo = 0.0
        var hi = 1.0
        for _ in 0..<20 {
            let mid = (lo + hi) * 0.5
            let (rt, gt, bt) = transform(mid)
            if relativeLuminance(red: rt, green: gt, blue: bt) > maxLuminance {
                lo = mid
            } else {
                hi = mid
            }
        }
        let (rf, gf, bf) = transform(hi)
        return (rf, gf, bf)
    }

    /// Computes the minimum `.mix(with: .black, by:)` factor needed so pure white text on the
    /// resulting color meets `targetContrast` (default `4.6` >= WCAG AA `4.5:1`).
    public static func wcagDarkenFactorForWhiteText(
        red: Double,
        green: Double,
        blue: Double,
        targetContrast: Double = 4.6
    ) -> Double {
        let maxLuminance = (1.05 / targetContrast) - 0.05
        let current = relativeLuminance(red: red, green: green, blue: blue)
        guard current > maxLuminance else { return 0.0 }
        // Binary search exact sRGB mix factor k in [0, 0.85] so luminance((1-k)*rgb) <= maxLuminance
        var lo = 0.0
        var hi = 0.85
        for _ in 0..<18 {
            let mid = (lo + hi) * 0.5
            let scale = 1.0 - mid
            let lum = relativeLuminance(red: red * scale, green: green * scale, blue: blue * scale)
            if lum > maxLuminance {
                lo = mid
            } else {
                hi = mid
            }
        }
        return hi
    }

    /// Ultra-compact Linear/Apple-Mail style relative timestamp (`now`, `4m`, `8h`, `3d`, `2w`)
    /// so trailing row columns stay narrow and scannable without `"8 hr. ago"` bloat.
    public static func compactRelativeTime(fromEpochMs epochMs: Int64, language: AppLanguage, now: Date = Date()) -> String {
        let elapsed = max(0, Int(now.timeIntervalSince1970 - Double(epochMs) / 1000.0))
        let mins = elapsed / 60
        let hours = mins / 60
        let days = hours / 24
        let weeks = days / 7
        let months = max(1, days / 30)
        let years = max(1, days / 365)

        switch language {
        case .simplifiedChinese:
            if elapsed < 60 { return "刚刚" }
            if mins < 60 { return "\(mins)分" }
            if hours < 24 { return "\(hours)时" }
            if days < 14 { return "\(days)天" }
            if weeks < 8 { return "\(weeks)周" }
            if months < 12 { return "\(months)月" }
            return "\(years)年"
        case .traditionalChinese:
            if elapsed < 60 { return "剛剛" }
            if mins < 60 { return "\(mins)分" }
            if hours < 24 { return "\(hours)時" }
            if days < 14 { return "\(days)天" }
            if weeks < 8 { return "\(weeks)週" }
            if months < 12 { return "\(months)月" }
            return "\(years)年"
        case .japanese:
            if elapsed < 60 { return "今" }
            if mins < 60 { return "\(mins)分" }
            if hours < 24 { return "\(hours)時間" }
            if days < 14 { return "\(days)日" }
            if weeks < 8 { return "\(weeks)週" }
            if months < 12 { return "\(months)か月" }
            return "\(years)年"
        case .korean:
            if elapsed < 60 { return "방금" }
            if mins < 60 { return "\(mins)분" }
            if hours < 24 { return "\(hours)시간" }
            if days < 14 { return "\(days)일" }
            if weeks < 8 { return "\(weeks)주" }
            if months < 12 { return "\(months)개월" }
            return "\(years)년"
        case .german:
            if elapsed < 60 { return "jetzt" }
            if mins < 60 { return "\(mins)m" }
            if hours < 24 { return "\(hours)h" }
            if days < 14 { return "\(days)T" }
            if weeks < 8 { return "\(weeks)W" }
            if months < 12 { return "\(months)M" }
            return "\(years)J"
        case .french:
            if elapsed < 60 { return "maint." }
            if mins < 60 { return "\(mins)m" }
            if hours < 24 { return "\(hours)h" }
            if days < 14 { return "\(days)j" }
            if weeks < 8 { return "\(weeks)sem" }
            if months < 12 { return "\(months)mois" }
            return "\(years)a"
        case .spanish:
            if elapsed < 60 { return "ahora" }
            if mins < 60 { return "\(mins)m" }
            if hours < 24 { return "\(hours)h" }
            if days < 14 { return "\(days)d" }
            if weeks < 8 { return "\(weeks)sem" }
            if months < 12 { return months == 1 ? "1 mes" : "\(months) meses" }
            return "\(years)a"
        case .portugueseBrazil:
            if elapsed < 60 { return "agora" }
            if mins < 60 { return "\(mins)m" }
            if hours < 24 { return "\(hours)h" }
            if days < 14 { return "\(days)d" }
            if weeks < 8 { return "\(weeks)sem" }
            if months < 12 { return months == 1 ? "1 mês" : "\(months) meses" }
            return "\(years)a"
        case .russian:
            if elapsed < 60 { return "сейчас" }
            if mins < 60 { return "\(mins)м" }
            if hours < 24 { return "\(hours)ч" }
            if days < 14 { return "\(days)д" }
            if weeks < 8 { return "\(weeks)нед" }
            if months < 12 { return "\(months)мес" }
            return "\(years)г"
        case .italian:
            if elapsed < 60 { return "ora" }
            if mins < 60 { return "\(mins)m" }
            if hours < 24 { return "\(hours)h" }
            if days < 14 { return "\(days)g" }
            if weeks < 8 { return "\(weeks)sett" }
            if months < 12 { return months == 1 ? "1 mese" : "\(months) mesi" }
            return "\(years)a"
        case .polish:
            if elapsed < 60 { return "teraz" }
            if mins < 60 { return "\(mins)m" }
            if hours < 24 { return "\(hours)h" }
            if days < 14 { return "\(days)d" }
            if weeks < 8 { return "\(weeks)tyg" }
            if months < 12 { return "\(months)mies" }
            return "\(years)r"
        case .system, .english:
            if elapsed < 60 { return "now" }
            if mins < 60 { return "\(mins)m" }
            if hours < 24 { return "\(hours)h" }
            if days < 14 { return "\(days)d" }
            if weeks < 8 { return "\(weeks)w" }
            if months < 12 { return "\(months)mo" }
            return "\(years)y"
        }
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
    /// Lifts near-black swatches in Dark Mode so dark labels stay clearly distinguishable.
    public static func labelSwatchColor(_ hex: String, colorScheme: ColorScheme = .light) -> Color {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        guard cleaned.count == 6, let val = UInt64(cleaned, radix: 16) else { return .accentColor }
        let r = Double((val >> 16) & 0xFF) / 255.0
        let g = Double((val >> 8) & 0xFF) / 255.0
        let b = Double(val & 0xFF) / 255.0
        let base = Color(red: r, green: g, blue: b)
        if colorScheme == .dark {
            let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b
            if luminance < 0.15 {
                return base.mix(with: .white, by: 0.42)
            }
        }
        return base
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

    /// Formats an account handle without forcing an `@` prefix on non-user sources
    /// (Atom/RSS feeds and public unauthenticated ntfy topics).
    public static func displayAccountHandle(_ account: FfiAccount) -> String {
        if account.forge == "feed" || (account.forge == "ntfy" && account.methodSlug == "none") {
            return account.login
        }
        return "@\(account.login)"
    }

    /// True when the provider's `mark_as_done` permanently deletes remote payloads (e.g., Gotify).
    public static func isDestructiveDone(_ account: FfiAccount?) -> Bool {
        account?.capabilities.doneSemantics == "delete_remote"
    }

    /// True when the notification may invoke Done/Dismiss/Delete on this account.
    /// Allows archiving/dismissing already-read items on non-destructive providers (matching Core).
    public static func canMarkAsDone(_ notification: FfiNotification, account: FfiAccount?) -> Bool {
        guard let account, account.capabilities.markAsDone else { return false }
        if account.capabilities.doneSemantics == "delete_remote" {
            return true
        }
        return notification.unread
            || account.capabilities.doneSemantics == "archive_inbox"
            || account.capabilities.doneSemantics == "local_dismiss"
    }
}
