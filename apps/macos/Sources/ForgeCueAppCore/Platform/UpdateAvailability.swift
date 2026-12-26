import Foundation

/// Inspects Sparkle 2 signing & feed metadata honestly without faking updates in local builds.
public enum UpdateAvailability {
    public enum Status: Equatable, Sendable {
        case sparkleConfigured(feedUrl: String)
        case unsignedLocalBuild
    }

    public static func inspect(
        infoDictionary: [String: Any] = Bundle.main.infoDictionary ?? [:]
    ) -> Status {
        guard let rawFeed = infoDictionary["SUFeedURL"] as? String,
              let rawKey = infoDictionary["SUPublicEDKey"] as? String
        else {
            return .unsignedLocalBuild
        }
        let feed = rawFeed.trimmingCharacters(in: .whitespacesAndNewlines)
        let key = rawKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !feed.isEmpty,
              !key.isEmpty,
              let url = URL(string: feed),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http"
        else {
            return .unsignedLocalBuild
        }
        return .sparkleConfigured(feedUrl: feed)
    }

    /// True only when running inside a real macOS `.app` bundle with a bundle identifier
    /// (false under headless `swift test` or direct SwiftPM CLI binaries).
    public static func isBundledApp(
        bundleURL: URL = Bundle.main.bundleURL,
        bundleIdentifier: String? = Bundle.main.bundleIdentifier
    ) -> Bool {
        guard bundleURL.pathExtension == "app",
              let id = bundleIdentifier?.trimmingCharacters(in: .whitespacesAndNewlines),
              !id.isEmpty
        else {
            return false
        }
        return true
    }
}
