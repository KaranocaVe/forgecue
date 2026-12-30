import AppKit
import SwiftUI

// MARK: - Apple Control Center / Reminders Solid Circular Subject Badge

/// Authentic Apple first-party circular icon badge with WCAG-calibrated fill so white glyphs
/// remain readable across green, orange, cyan, and accent-colored focused selections.
public struct SubjectIconBadge: View {
    let subjectType: String
    let state: String?
    let stateTone: String?
    let unread: Bool
    let monochrome: Bool
    var size: CGFloat = 28

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.backgroundProminence) private var backgroundProminence

    public init(
        subjectType: String,
        state: String?,
        stateTone: String? = nil,
        unread: Bool,
        monochrome: Bool,
        size: CGFloat = 28
    ) {
        self.subjectType = subjectType
        self.state = state
        self.stateTone = stateTone
        self.unread = unread
        self.monochrome = monochrome
        self.size = size
    }

    public var body: some View {
        let symbol = PresentationMapping.subjectSymbol(subjectType: subjectType, state: state)
        let isProminentSelection = (backgroundProminence == .increased)
        let isActiveColored = unread && !monochrome
        let semanticTint: Color = if !isActiveColored {
            .secondary
        } else if let state, !state.isEmpty, let stateTone {
            PresentationMapping.color(forSemanticTone: stateTone)
        } else {
            PresentationMapping.subjectColor(
                subjectType: subjectType,
                state: state,
                monochrome: false
            )
        }

        ZStack {
            Circle()
                .fill(circleFill(
                    isProminentSelection: isProminentSelection,
                    isActiveColored: isActiveColored,
                    semanticTint: semanticTint
                ))

            Image(systemName: symbol)
                .font(.system(size: size * 0.48, weight: .semibold))
                .foregroundStyle(glyphColor(
                    isProminentSelection: isProminentSelection,
                    isActiveColored: isActiveColored
                ))
        }
        .frame(width: size, height: size)
    }

    private func circleFill(
        isProminentSelection: Bool,
        isActiveColored: Bool,
        semanticTint: Color
    ) -> Color {
        if isProminentSelection {
            return Color(nsColor: .alternateSelectedControlTextColor).opacity(0.22)
        }
        if isActiveColored {
            return SidebarSmartTile.accessibleTileColor(for: semanticTint, colorScheme: colorScheme)
        }
        return Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09)
    }

    private func glyphColor(isProminentSelection: Bool, isActiveColored: Bool) -> Color {
        if isProminentSelection {
            return Color(nsColor: .alternateSelectedControlTextColor)
        }
        if isActiveColored {
            return .white
        }
        return .secondary
    }
}

// MARK: - Apple System Settings / Passwords Rounded-Square Icon Badge

/// Crisp macOS 26/27 rounded-square tinted SF Symbol badge (System Settings & Passwords Hero).
public struct CategoryIconBadge: View {
    let symbolName: String
    let tint: Color
    var size: CGFloat = 32
    var iconScale: CGFloat = 0.50
    var muted: Bool = false

    @Environment(\.colorScheme) private var colorScheme

    public init(
        symbolName: String,
        tint: Color,
        size: CGFloat = 32,
        iconScale: CGFloat = 0.50,
        muted: Bool = false
    ) {
        self.symbolName = symbolName
        self.tint = tint
        self.size = size
        self.iconScale = iconScale
        self.muted = muted
    }

    public var body: some View {
        let radius = size * 0.25
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)

        ZStack {
            if muted {
                shape
                    .fill(
                        colorScheme == .dark
                            ? Color.white.opacity(0.11)
                            : Color.primary.opacity(0.08)
                    )
                    .overlay {
                        if colorScheme == .dark {
                            shape.strokeBorder(Color.white.opacity(0.12), lineWidth: 0.5)
                        }
                    }

                Image(systemName: symbolName)
                    .font(.system(size: size * iconScale, weight: .semibold))
                    .foregroundStyle(.secondary)
            } else {
                let calibrated = SidebarSmartTile.accessibleTileColor(for: tint, colorScheme: colorScheme)
                shape
                    .fill(
                        LinearGradient(
                            colors: [
                                calibrated,
                                calibrated.mix(with: .black, by: colorScheme == .dark ? 0.14 : 0.12),
                            ],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )

                Image(systemName: symbolName)
                    .font(.system(size: size * iconScale, weight: .semibold))
                    .foregroundStyle(.white)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

// MARK: - Cached Circular Avatar

/// Circular actor / account avatar backed by bounded `AvatarImageCache` with >=10pt monogram floor.
public struct CircularAvatarView: View {
    let urlString: String?
    let seed: String
    let fallbackSymbol: String?
    var size: CGFloat = 40
    var customTint: Color? = nil

    @State private var loadedEntry: (url: String, image: NSImage)?
    @Environment(\.colorScheme) private var colorScheme

    public init(
        urlString: String?,
        seed: String,
        fallbackSymbol: String? = nil,
        size: CGFloat = 40,
        customTint: Color? = nil
    ) {
        self.urlString = urlString
        self.seed = seed
        self.fallbackSymbol = fallbackSymbol
        self.size = size
        self.customTint = customTint
    }

    private var validatedUrl: URL? {
        guard let raw = urlString,
              let url = URL(string: raw),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http"
        else { return nil }
        return url
    }

    public var body: some View {
        let tint = customTint ?? PresentationMapping.avatarTint(for: seed)
        let matchingLoaded = (loadedEntry?.url == urlString) ? loadedEntry?.image : nil
        let image = matchingLoaded ?? validatedUrl.flatMap { AvatarImageCache.shared.cachedImage(for: $0) }

        Group {
            if let image {
                Image(nsImage: image)
                    .resizable()
                    .scaledToFill()
            } else {
                fallbackCircle(tint: tint)
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .overlay(
            Circle()
                .strokeBorder(Color.primary.opacity(0.10), lineWidth: 0.5)
        )
        .task(id: urlString) {
            guard let raw = urlString, let url = validatedUrl else {
                loadedEntry = nil
                return
            }
            if let hit = AvatarImageCache.shared.cachedImage(for: url) {
                loadedEntry = (raw, hit)
                return
            }
            let fetched = await AvatarImageCache.shared.loadImage(for: url)
            guard !Task.isCancelled else { return }
            if let fetched {
                loadedEntry = (raw, fetched)
            } else if loadedEntry?.url != raw {
                loadedEntry = nil
            }
        }
        .accessibilityHidden(true)
    }

    private func fallbackCircle(tint: Color) -> some View {
        let calibrated = SidebarSmartTile.accessibleTileColor(for: tint, colorScheme: colorScheme)
        return ZStack {
            Circle()
                .fill(
                    LinearGradient(
                        colors: [
                            calibrated,
                            calibrated.mix(with: .black, by: colorScheme == .dark ? 0.16 : 0.12),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )

            if let fallbackSymbol {
                Image(systemName: fallbackSymbol)
                    .font(.system(size: max(10, size * 0.44), weight: .semibold))
                    .foregroundStyle(.white)
            } else if PresentationMapping.isNetworkHostLabel(seed) {
                Image(systemName: "server.rack")
                    .font(.system(size: max(10, size * 0.44), weight: .semibold))
                    .foregroundStyle(.white)
            } else if size <= 24 {
                // Never draw sub-10pt monogram text inside tiny 20–24pt inline avatars (`typography.md`).
                Image(systemName: "person.fill")
                    .font(.system(size: max(10, size * 0.48), weight: .semibold))
                    .foregroundStyle(.white)
            } else {
                Text(PresentationMapping.initials(for: seed))
                    .font(.system(size: max(10, size * 0.38), weight: .semibold, design: .rounded))
                    .foregroundStyle(.white)
            }
        }
    }
}
