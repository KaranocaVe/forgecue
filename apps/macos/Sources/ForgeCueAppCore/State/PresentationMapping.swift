import AppKit
import ForgeCueFFI
#if DEBUG || FORGECUE_DEMO_HARNESS
import os
#endif
import SwiftUI

/// Platform-independent semantic tone wire values emitted by Rust Core (`SemanticTone`).
public enum SemanticTone: String, Equatable, Hashable, Sendable {
    case neutral
    case accent
    case positive
    case warning
    case critical
    case merged

    public init(wireValue: String) {
        let normalized = wireValue.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        self = SemanticTone(rawValue: normalized) ?? .neutral
    }

    public var color: Color {
        switch self {
        case .neutral: return .secondary
        case .accent: return .blue
        case .positive: return .green
        case .warning: return .orange
        case .critical: return .red
        case .merged: return .purple
        }
    }
}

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
    @MainActor private static var relativeDayFormatters: [AppLanguage: DateFormatter] = [:]
    @MainActor private static var sameYearDateFormatters: [AppLanguage: DateFormatter] = [:]
    @MainActor private static var otherYearDateFormatters: [AppLanguage: DateFormatter] = [:]
    @MainActor private static let localIsoDateFormatter: DateFormatter = {
        let f = DateFormatter()
        f.calendar = Calendar(identifier: .gregorian)
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd"
        return f
    }()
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

    @MainActor
    private static func relativeDayFormatter(for language: AppLanguage) -> DateFormatter {
        if let cached = relativeDayFormatters[language] {
            return cached
        }
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .none
        formatter.doesRelativeDateFormatting = true
        formatter.locale = language.locale
        relativeDayFormatters[language] = formatter
        return formatter
    }

    @MainActor
    private static func sameYearDateFormatter(for language: AppLanguage) -> DateFormatter {
        if let cached = sameYearDateFormatters[language] {
            return cached
        }
        let formatter = DateFormatter()
        formatter.locale = language.locale
        formatter.setLocalizedDateFormatFromTemplate("MMMMd")
        sameYearDateFormatters[language] = formatter
        return formatter
    }

    @MainActor
    private static func otherYearDateFormatter(for language: AppLanguage) -> DateFormatter {
        if let cached = otherYearDateFormatters[language] {
            return cached
        }
        let formatter = DateFormatter()
        formatter.dateStyle = .medium
        formatter.timeStyle = .none
        formatter.locale = language.locale
        otherYearDateFormatters[language] = formatter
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

    /// Maps a Rust Core semantic tone wire string (`"neutral"`, `"accent"`, `"positive"`,
    /// `"warning"`, `"critical"`, `"merged"`) to its macOS system `Color`.
    public static func color(forSemanticTone wireValue: String) -> Color {
        SemanticTone(wireValue: wireValue).color
    }

    /// Dynamic macOS system color for a notification's subject state, consuming Core's pre-computed
    /// `notification.stateTone` directly when state is present.
    public static func subjectColor(
        for notification: FfiNotification,
        monochrome: Bool
    ) -> Color {
        if monochrome {
            return .secondary
        }
        if let state = notification.state, !state.isEmpty {
            return SemanticTone(wireValue: notification.stateTone).color
        }
        return statelessSubjectColor(subjectType: notification.subjectType)
    }

    /// Dynamic macOS system color for notification subject state, delegating stateful tone
    /// classification directly to Rust Core (`ffiSemanticToneForSubjectState`).
    public static func subjectColor(
        subjectType: String,
        state: String?,
        monochrome: Bool
    ) -> Color {
        if monochrome {
            return .secondary
        }
        if let state, !state.isEmpty {
            return SemanticTone(
                wireValue: ffiSemanticToneForSubjectState(state: state, subjectType: subjectType)
            ).color
        }
        return statelessSubjectColor(subjectType: subjectType)
    }

    private static func statelessSubjectColor(subjectType: String) -> Color {
        switch subjectType {
        case "Release", "Task", "RepositoryInvitation":
            return .blue
        case "Discussion", "AgentSessionThread", "ProjectUpdate":
            return .indigo
        case "Topic":
            return .teal
        case "Message":
            return .cyan
        case "Alert":
            return .red
        case "FeedEntry", "CheckSuite", "WorkflowRun",
             "RepositoryVulnerabilityAlert", "RepositoryDependabotAlertsThread", "RepositoryAdvisory":
            return .orange
        case "ChangeList":
            return .green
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
        case "huggingface": return .yellow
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

    /// Appearance-calibrated forge tint ensuring WCAG-legible symbol contrast on Dark Mode
    /// sidebars and Settings master lists (lifting deep indigo/purple/blue/red hues in Dark Mode).
    public static func adaptiveForgeTint(_ forge: String, colorScheme: ColorScheme) -> Color {
        let base = forgeTint(forge)
        guard colorScheme == .dark else { return base }
        switch forge.lowercased() {
        case "github", "linear", "bitbucket", "gotify", "gitee", "sentry":
            return base.mix(with: .white, by: 0.28)
        default:
            return base.mix(with: .white, by: 0.12)
        }
    }

    /// Resolves a provider's canonical display name directly from Rust Core's `FfiProviderDescriptor` list.
    public static func providerDisplayName(
        for forge: String,
        providers: [FfiProviderDescriptor]
    ) -> String {
        if let match = providers.first(where: { $0.id.caseInsensitiveCompare(forge) == .orderedSame }) {
            return match.displayName
        }
        return forge.capitalized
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
        SemanticTone(wireValue: ffiSemanticToneForUrgency(urgency: urgency)).color
    }

    public static func urgencyColor(for notification: FfiNotification) -> Color {
        SemanticTone(wireValue: notification.urgencyTone).color
    }

    public static func checkStatusColor(_ status: String) -> Color {
        SemanticTone(wireValue: ffiSemanticToneForCheckStatus(status: status)).color
    }

    public static func reviewDecisionColor(_ decision: String) -> Color {
        SemanticTone(wireValue: ffiSemanticToneForReviewDecision(decision: decision)).color
    }

    #if DEBUG || FORGECUE_DEMO_HARNESS
    private static let screenshotDemoModeLock = OSAllocatedUnfairLock(initialState: false)

    /// Enables display-only loopback hostname and container sanitization strictly during
    /// showcase screenshot runs. Compiled out to constant `false` in production Release builds.
    public static var isScreenshotDemoMode: Bool {
        get { screenshotDemoModeLock.withLock { $0 } }
        set { screenshotDemoModeLock.withLock { $0 = newValue } }
    }
    #else
    /// Always `false` in production Release builds (demo rewriting compiled out completely).
    @inlinable
    public static var isScreenshotDemoMode: Bool { false }
    #endif

    /// Clean user-facing hostname stripping redundant `http://` or `https://` prefixes.
    /// In DEBUG/demo harness builds with opt-in screenshot demo mode enabled, rewrites ephemeral
    /// loopback hosts to realistic domains; zero-cost passthrough in Release builds.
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
        #if DEBUG || FORGECUE_DEMO_HARNESS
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
        #else
        return host
        #endif
    }

    /// Clean user-facing container/repository name sourced directly from Core `notification.displayContainerName`.
    public static func displayContainerName(for notification: FfiNotification) -> String {
        displayContainerName(notification.displayContainerName)
    }

    /// Clean user-facing container/repository name for container summaries and section headers.
    /// Zero-cost passthrough in Release builds; in opt-in DEBUG screenshot demo mode, strips
    /// ephemeral loopback host prefixes (e.g. `127.0.0.1/Homelab Rack` -> `Homelab Rack`).
    public static func displayContainerName(_ raw: String) -> String {
        #if DEBUG || FORGECUE_DEMO_HARNESS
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
        #else
        return raw
        #endif
    }

    #if DEBUG || FORGECUE_DEMO_HARNESS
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
    #endif

    /// Deterministic soft semantic avatar tint derived from handle/owner name via Rust Core's
    /// canonical 64-bit DJB2 palette hash (`ffiAvatarPaletteIndex`).
    /// Optionally avoids a colliding tint (e.g. a corner forge badge) so badge and avatar stay distinct.
    public static func avatarTint(for seed: String, avoiding avoid: Color? = nil) -> Color {
        let palette: [Color] = [.blue, .indigo, .purple, .teal, .mint, .orange, .pink, .cyan]
        var idx = Int(ffiAvatarPaletteIndex(seed: seed, paletteLen: UInt32(palette.count)))
        if let avoid, palette[idx] == avoid {
            idx = (idx + 3) % palette.count
        }
        return palette[idx]
    }

    /// Clean 1–2 letter monogram for circular avatar fallbacks.
    /// Returns `"?"` for network host literals (`localhost`, IPv4, IPv6) so callers never render
    /// cryptic numeric pairs like `"10"`.
    public static func initials(for name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "?" }
        let cleaned = trimmed.hasPrefix("@") ? String(trimmed.dropFirst()) : trimmed
        if isNetworkHostLabel(cleaned) {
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

    /// True when `label` represents a network host literal (`localhost`, IPv4, IPv6, bracketed IPv6,
    /// or any of them with `:port`) rather than a human/org name. Delegated directly to Rust Core.
    public static func isNetworkHostLabel(_ label: String) -> Bool {
        ffiIsNetworkHostLabel(label: label)
    }

    /// Backwards-compatible alias delegating directly to `isNetworkHostLabel(_:)`.
    public static func isIpOrHostAddress(_ value: String) -> Bool {
        isNetworkHostLabel(value)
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
    /// delegating bucket classification directly to Rust Core (`ffiClassifyRelativeTime`) and
    /// resolving localized labels from `Localizable.xcstrings` across all 12 supported languages.
    public static func compactRelativeTime(fromEpochMs epochMs: Int64, language: AppLanguage, now: Date = Date()) -> String {
        let nowEpochMs = Int64(now.timeIntervalSince1970 * 1000.0)
        let classified = ffiClassifyRelativeTime(
            updatedAtEpochMs: epochMs,
            nowEpochMs: nowEpochMs,
            useCalendarAfterDays: nil
        )
        let count = Int(clamping: classified.count)
        switch classified.bucket {
        case "just_now":
            return L10n.t("time.compact.now", language: language)
        case "minutes":
            return L10n.f("time.compact.minutes", language: language, count)
        case "hours":
            return L10n.f("time.compact.hours", language: language, count)
        case "days":
            return L10n.f("time.compact.days", language: language, count)
        case "weeks":
            return L10n.f("time.compact.weeks", language: language, count)
        case "months":
            return L10n.plural("time.compact.months", count: count, language: language)
        case "years":
            return L10n.f("time.compact.years", language: language, count)
        default:
            return L10n.t("time.compact.now", language: language)
        }
    }

    /// Zero-parse localized abbreviated relative time delegating bucket classification to Rust Core
    /// (`ffiClassifyRelativeTime`) and rendering via cached Apple ICU `RelativeDateTimeFormatter`.
    @MainActor
    public static func relativeTime(
        fromEpochMs epochMs: Int64,
        language: AppLanguage,
        now: Date = Date()
    ) -> String {
        let nowEpochMs = Int64(now.timeIntervalSince1970 * 1000.0)
        let classified = ffiClassifyRelativeTime(
            updatedAtEpochMs: epochMs,
            nowEpochMs: nowEpochMs,
            useCalendarAfterDays: nil
        )
        let formatter = relativeFormatter(for: language)
        let count = Int(clamping: classified.count)
        switch classified.bucket {
        case "just_now":
            return formatter.localizedString(fromTimeInterval: 0)
        case "minutes":
            return formatter.localizedString(from: DateComponents(minute: -count))
        case "hours":
            return formatter.localizedString(from: DateComponents(hour: -count))
        case "days":
            return formatter.localizedString(from: DateComponents(day: -count))
        case "weeks":
            return formatter.localizedString(from: DateComponents(weekOfYear: -count))
        case "months":
            return formatter.localizedString(from: DateComponents(month: -count))
        case "years":
            return formatter.localizedString(from: DateComponents(year: -count))
        case "calendar_date":
            if let date = calendarDate(year: Int(classified.year), month: Int(classified.month), day: Int(classified.day)) {
                return otherYearDateFormatter(for: language).string(from: date)
            }
            return formatter.localizedString(fromTimeInterval: 0)
        default:
            return formatter.localizedString(fromTimeInterval: 0)
        }
    }

    /// Formats a `GroupBy::Date` `YYYY-MM-DD` section header using Rust Core's `ffiClassifyDateGroup`
    /// (`today`, `yesterday`, `same_year`, `other_year`) and cached locale-aware ICU `DateFormatter`s.
    @MainActor
    public static func formatDateGroup(
        _ isoDate: String,
        language: AppLanguage,
        now: Date = Date()
    ) -> String {
        let localTodayIso = localIsoDateFormatter.string(from: now)
        guard let classified = ffiClassifyDateGroup(isoDate: isoDate, localTodayIso: localTodayIso) else {
            return isoDate
        }
        switch classified.bucket {
        case "today":
            return relativeDayFormatter(for: language).string(from: Date())
        case "yesterday":
            if let yesterday = Calendar.current.date(byAdding: .day, value: -1, to: Date()) {
                return relativeDayFormatter(for: language).string(from: yesterday)
            }
            return isoDate
        case "same_year":
            let currentYear = Calendar.current.component(.year, from: now)
            if let date = calendarDate(year: currentYear, month: Int(classified.month), day: Int(classified.day)) {
                return sameYearDateFormatter(for: language).string(from: date)
            }
            return isoDate
        case "other_year":
            if let date = calendarDate(year: Int(classified.year), month: Int(classified.month), day: Int(classified.day)) {
                return otherYearDateFormatter(for: language).string(from: date)
            }
            return isoDate
        default:
            return isoDate
        }
    }

    private static func calendarDate(year: Int, month: Int, day: Int) -> Date? {
        var components = DateComponents()
        components.calendar = Calendar(identifier: .gregorian)
        components.timeZone = TimeZone.current
        components.year = year
        components.month = month
        components.day = day
        components.hour = 12
        return components.date
    }

    /// Zero-parse formatted medium date/time from Rust Unix epoch milliseconds.
    @MainActor
    public static func formattedDateTime(fromEpochMs epochMs: Int64, language: AppLanguage) -> String {
        let date = Date(timeIntervalSince1970: Double(epochMs) / 1000.0)
        return mediumDateFormatter(for: language).string(from: date)
    }

    /// Parse ISO-8601 timestamp using cached formatters (backwards-compatible helper).
    @MainActor
    public static func relativeTime(fromIso iso: String, language: AppLanguage, now: Date = Date()) -> String {
        guard let date = isoFractionalFormatter.date(from: iso) ?? isoStandardFormatter.date(from: iso) else {
            return ""
        }
        return relativeTime(fromEpochMs: Int64(date.timeIntervalSince1970 * 1000.0), language: language, now: now)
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

    /// Parse a 6-character hex color from a Forge label and adjust lightness via Rust Core
    /// (`ffiWcagAdjustedLabelRgb`) so it meets WCAG AA `4.5:1` contrast on light/dark surfaces.
    public static func labelSwatchColor(_ hex: String, colorScheme: ColorScheme = .light) -> Color {
        guard let rgb = ffiWcagAdjustedLabelRgb(hex: hex, isDark: colorScheme == .dark) else {
            return .accentColor
        }
        return Color(
            red: Double(rgb.r) / 255.0,
            green: Double(rgb.g) / 255.0,
            blue: Double(rgb.b) / 255.0
        )
    }

    /// Formats a portable accelerator string (e.g. `CommandOrControl+Shift+G`) using
    /// standard macOS modifier symbol ordering (`⌃⌥⇧⌘` per `keyboards.md › Custom keyboard shortcuts`),
    /// normalizing valid portable accelerators through Rust Core's `ffiValidateShortcut`.
    public static func formattedShortcut(_ accelerator: String) -> String {
        if let parsed = try? ffiValidateShortcut(raw: accelerator) {
            var out = ""
            if parsed.hasControl { out += "⌃" }
            if parsed.hasAlt { out += "⌥" }
            if parsed.hasShift { out += "⇧" }
            if parsed.hasCommandOrControl { out += "⌘" }
            return out + parsed.key.uppercased()
        }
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

    /// Canonical user-facing account handle sourced directly from Rust Core (`account.displayHandle`).
    public static func displayAccountHandle(_ account: FfiAccount) -> String {
        account.displayHandle
    }

    /// True when Rust Core marks the notification as eligible for Done/Dismiss/Delete.
    public static func canMarkAsDone(_ notification: FfiNotification) -> Bool {
        notification.eligibility.canMarkDone
    }

    /// Backwards-compatible overload delegating directly to `notification.eligibility`.
    public static func canMarkAsDone(_ notification: FfiNotification, account _: FfiAccount?) -> Bool {
        notification.eligibility.canMarkDone
    }

    /// True when Rust Core marks the notification's Done action as destructive remote deletion.
    public static func isDestructiveDone(_ notification: FfiNotification) -> Bool {
        notification.eligibility.isDestructiveDone
    }

    /// True when Rust Core marks the notification's Done action as safe for automatic / unguarded Done.
    public static func isSafeForAutoDone(_ notification: FfiNotification) -> Bool {
        notification.eligibility.isSafeForAutoDone
    }

    /// Account-level fallback helper for contexts without a specific notification (e.g., repo-group headers).
    public static func isDestructiveDone(_ account: FfiAccount?) -> Bool {
        account?.capabilities.isDestructiveDone == true
    }

    /// Account-level fallback helper for contexts without a specific notification (e.g., repo-group headers).
    public static func isSafeForAutoDone(_ account: FfiAccount?) -> Bool {
        account?.capabilities.isSafeForAutoDone == true
    }
}
