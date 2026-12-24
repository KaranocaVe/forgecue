import AppKit
import ForgeCueFFI
import SwiftUI

// MARK: - macOS 26+ Liquid Glass Scroll Edge Compatibility Modifier

public extension View {
    /// Applies macOS 26+ soft scroll edge separation below floating headers/bars
    /// while degrading cleanly on macOS 15 (`liquid-glass.md`, `layout.md`).
    @ViewBuilder
    func forgeCueScrollEdgeTop() -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self.scrollEdgeEffectStyle(.soft, for: .top)
        } else {
            self
        }
        #else
        self
        #endif
    }
}

// MARK: - Apple System Settings / Internet Accounts Rounded Badge

/// Crisp macOS 26/27 rounded-square tinted SF Symbol badge (`02_change-system-settings`, `48_internet-accounts`).
public struct CategoryIconBadge: View {
    let symbolName: String
    let tint: Color
    var size: CGFloat = 32
    var iconScale: CGFloat = 0.50

    public init(symbolName: String, tint: Color, size: CGFloat = 32, iconScale: CGFloat = 0.50) {
        self.symbolName = symbolName
        self.tint = tint
        self.size = size
        self.iconScale = iconScale
    }

    public var body: some View {
        let radius = size * 0.25
        ZStack {
            RoundedRectangle(cornerRadius: radius, style: .continuous)
                .fill(
                    LinearGradient(
                        colors: [tint.opacity(0.86), tint],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )
                .overlay(
                    RoundedRectangle(cornerRadius: radius, style: .continuous)
                        .strokeBorder(.white.opacity(0.18), lineWidth: 0.5)
                )

            Image(systemName: symbolName)
                .font(.system(size: size * iconScale, weight: .semibold))
                .foregroundStyle(.white)
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

// MARK: - Cached Circular Avatar (`AvatarImageCache` + Instant Monogram Fallback)

/// Circular actor / account avatar backed by bounded `AvatarImageCache` with instant monogram fallback.
public struct CircularAvatarView: View {
    let urlString: String?
    let seed: String
    let fallbackSymbol: String?
    var size: CGFloat = 40
    var customTint: Color? = nil

    @State private var loadedImage: NSImage?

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
        let image = loadedImage ?? validatedUrl.flatMap { AvatarImageCache.shared.cachedImage(for: $0) }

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
                .strokeBorder(Color.primary.opacity(0.12), lineWidth: 0.5)
        )
        .task(id: urlString) {
            guard let url = validatedUrl else {
                loadedImage = nil
                return
            }
            if let hit = AvatarImageCache.shared.cachedImage(for: url) {
                loadedImage = hit
                return
            }
            loadedImage = await AvatarImageCache.shared.loadImage(for: url)
        }
        .accessibilityHidden(true)
    }

    private func fallbackCircle(tint: Color) -> some View {
        ZStack {
            Circle()
                .fill(
                    LinearGradient(
                        colors: [tint.opacity(0.84), tint],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )

            if let fallbackSymbol {
                Image(systemName: fallbackSymbol)
                    .font(.system(size: size * 0.44, weight: .semibold))
                    .foregroundStyle(.white)
            } else {
                Text(PresentationMapping.initials(for: seed))
                    .font(.system(size: size * 0.37, weight: .semibold, design: .rounded))
                    .foregroundStyle(.white)
            }
        }
    }
}

// MARK: - Apple Mail Category Capsule Bar (`04_mail_welcome`, `05_mail_search`)

/// Horizontal expanding-capsule category filter bar modeled directly on macOS 27 Apple Mail,
/// adapting contrast cleanly for `colorSchemeContrast == .increased` and Light/Dark WCAG AA.
public struct MailCategoryPillBar: View {
    @Binding var selection: InboxCategory
    let language: AppLanguage

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(selection: Binding<InboxCategory>, language: AppLanguage) {
        self._selection = selection
        self.language = language
    }

    public var body: some View {
        let increased = (contrast == .increased)

        HStack(spacing: 6) {
            ForEach(InboxCategory.allCases) { category in
                let isSelected = (selection == category)
                Button {
                    if reduceMotion {
                        selection = category
                    } else {
                        withAnimation(.snappy(duration: 0.22)) {
                            selection = category
                        }
                    }
                } label: {
                    HStack(spacing: 5) {
                        Image(systemName: category.symbolName)
                            .font(.system(size: 11.5, weight: .semibold))
                        if isSelected {
                            Text(category.title(language: language))
                                .font(.subheadline.weight(.semibold))
                                .lineLimit(1)
                        }
                    }
                    .foregroundStyle(isSelected ? Color.white : (increased ? Color.primary : Color.secondary))
                    .padding(.horizontal, isSelected ? 12 : 11)
                    .frame(height: 26)
                    .frame(maxWidth: isSelected ? .infinity : nil)
                    .background(
                        isSelected
                            ? category.tint.mix(with: .black, by: colorScheme == .light ? 0.14 : 0.04)
                            : Color.primary.opacity(increased ? 0.14 : (colorScheme == .dark ? 0.085 : 0.06)),
                        in: Capsule()
                    )
                    .overlay(
                        Capsule()
                            .strokeBorder(
                                increased ? Color.primary.opacity(isSelected ? 0.45 : 0.3) : Color.clear,
                                lineWidth: increased ? 1 : 0
                            )
                    )
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .help(category.title(language: language))
                .accessibilityLabel(category.title(language: language))
                .accessibilityAddTraits(isSelected ? [.isSelected] : [])
            }
        }
    }
}

// MARK: - Apple Mail Contextual Capsule Banner (`19_mail_reduce-junk-mail`)

/// Full-capsule translucent contextual banner with semantic icon, message, tinted pill CTA, and dismiss.
public struct ContextualCapsuleBanner: View {
    let symbolName: String
    let tint: Color
    let message: String
    let actionTitle: String?
    let onAction: (() -> Void)?
    let onDismiss: (() -> Void)?
    let dismissLabel: String

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(
        symbolName: String,
        tint: Color,
        message: String,
        actionTitle: String? = nil,
        onAction: (() -> Void)? = nil,
        onDismiss: (() -> Void)? = nil,
        dismissLabel: String = "Dismiss"
    ) {
        self.symbolName = symbolName
        self.tint = tint
        self.message = message
        self.actionTitle = actionTitle
        self.onAction = onAction
        self.onDismiss = onDismiss
        self.dismissLabel = dismissLabel
    }

    public var body: some View {
        let increased = (contrast == .increased)

        HStack(spacing: 8) {
            Image(systemName: symbolName)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(tint)

            Text(message)
                .font(.subheadline.weight(.medium))
                .foregroundStyle(.primary)
                .lineLimit(2)

            Spacer(minLength: 4)

            if let actionTitle, let onAction {
                Button(actionTitle, action: onAction)
                    .buttonStyle(.plain)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(increased ? Color.primary : tint)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(tint.opacity(colorScheme == .dark ? 0.24 : 0.16), in: Capsule())
            }

            if let onDismiss {
                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 22, height: 22)
                        .background(Color.primary.opacity(0.08), in: Circle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(dismissLabel)
            }
        }
        .padding(.leading, 12)
        .padding(.trailing, 8)
        .padding(.vertical, 6)
        .background(
            Color.primary.opacity(increased ? 0.12 : (colorScheme == .dark ? 0.08 : 0.055)),
            in: Capsule()
        )
        .overlay(
            Capsule()
                .strokeBorder(
                    increased ? Color.primary.opacity(0.35) : Color.clear,
                    lineWidth: increased ? 1 : 0
                )
        )
    }
}

// MARK: - Apple Mail Accent-Bar Contextual Callout Card (`16_tile-app-windows`)

/// Clean Apple Mail reader callout card with a 3.5pt leading semantic bar for CI checks,
/// PR review status, or action errors.
public struct AccentBarCalloutCard<TrailingContent: View, BottomContent: View>: View {
    let accentColor: Color
    let symbolName: String
    let title: String
    let subtitle: String?
    private let trailing: () -> TrailingContent
    private let bottom: () -> BottomContent

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(
        accentColor: Color,
        symbolName: String,
        title: String,
        subtitle: String? = nil,
        @ViewBuilder trailing: @escaping () -> TrailingContent = { EmptyView() },
        @ViewBuilder bottom: @escaping () -> BottomContent = { EmptyView() }
    ) {
        self.accentColor = accentColor
        self.symbolName = symbolName
        self.title = title
        self.subtitle = subtitle
        self.trailing = trailing
        self.bottom = bottom
    }

    public var body: some View {
        let increased = (contrast == .increased)

        HStack(spacing: 12) {
            RoundedRectangle(cornerRadius: 2, style: .continuous)
                .fill(accentColor)
                .frame(width: 3.5)
                .padding(.vertical, 2)

            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .center, spacing: 10) {
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 6) {
                            Image(systemName: symbolName)
                                .font(.system(size: 12.5, weight: .semibold))
                                .foregroundStyle(accentColor)
                            Text(title)
                                .font(.callout.weight(.semibold))
                                .foregroundStyle(.primary)
                        }
                        if let subtitle, !subtitle.isEmpty {
                            Text(subtitle)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                    }
                    Spacer(minLength: 8)
                    trailing()
                }
                bottom()
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            Color.primary.opacity(colorScheme == .dark ? 0.055 : 0.038),
            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(
                    Color.primary.opacity(increased ? 0.30 : (colorScheme == .dark ? 0.08 : 0.06)),
                    lineWidth: increased ? 1 : 0.5
                )
        )
    }
}

// MARK: - Native SwiftUI Wrapping Flow Layout (Labels, Reactions, Tokens)

/// Genuine SwiftUI `Layout` that wraps heterogeneous pill chips cleanly across rows
/// and clamps unusually wide chips to the available container width.
public struct FlowLayout: Layout {
    public var spacing: CGFloat
    public var lineSpacing: CGFloat

    public init(spacing: CGFloat = 6, lineSpacing: CGFloat = 6) {
        self.spacing = spacing
        self.lineSpacing = lineSpacing
    }

    public func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let maxWidth = proposal.width ?? .infinity
        let childProposal = ProposedViewSize(width: maxWidth.isFinite ? maxWidth : nil, height: nil)
        var currentX: CGFloat = 0
        var currentY: CGFloat = 0
        var rowHeight: CGFloat = 0
        var totalWidth: CGFloat = 0

        for subview in subviews {
            let natural = subview.sizeThatFits(childProposal)
            let clampedW = min(natural.width, maxWidth)
            if currentX > 0 && currentX + clampedW > maxWidth {
                currentX = 0
                currentY += rowHeight + lineSpacing
                rowHeight = 0
            }
            currentX += clampedW + spacing
            rowHeight = max(rowHeight, natural.height)
            totalWidth = max(totalWidth, currentX - spacing)
        }
        return CGSize(width: min(maxWidth, totalWidth), height: currentY + rowHeight)
    }

    public func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let maxWidth = bounds.width
        let childProposal = ProposedViewSize(width: maxWidth, height: nil)
        var currentX = bounds.minX
        var currentY = bounds.minY
        var rowHeight: CGFloat = 0

        for subview in subviews {
            let natural = subview.sizeThatFits(childProposal)
            let clampedW = min(natural.width, maxWidth)
            if currentX > bounds.minX && currentX + clampedW > bounds.maxX {
                currentX = bounds.minX
                currentY += rowHeight + lineSpacing
                rowHeight = 0
            }
            subview.place(
                at: CGPoint(x: currentX, y: currentY),
                anchor: .topLeading,
                proposal: ProposedViewSize(width: clampedW, height: natural.height)
            )
            currentX += clampedW + spacing
            rowHeight = max(rowHeight, natural.height)
        }
    }
}
