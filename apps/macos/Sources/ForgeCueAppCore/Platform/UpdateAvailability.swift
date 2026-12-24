import Foundation

/// Inspects Sparkle 2 signing & feed metadata honestly without faking updates in local builds.
public enum UpdateAvailability {
    public enum Status: Equatable, Sendable {
        case sparkleConfigured(feedUrl: String)
        case unsignedLocalBuild
    }

    public static func inspect() -> Status {
        let info = Bundle.main.infoDictionary ?? [:]
        if let feed = info["SUFeedURL"] as? String,
           !feed.isEmpty,
           let key = info["SUPublicEDKey"] as? String,
           !key.isEmpty
        {
            return .sparkleConfigured(feedUrl: feed)
        }
        return .unsignedLocalBuild
    }
}
