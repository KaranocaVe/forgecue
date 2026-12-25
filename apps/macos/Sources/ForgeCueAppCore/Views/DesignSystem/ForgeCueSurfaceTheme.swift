import AppKit
import ForgeCueFFI
import SwiftUI

// MARK: - macOS 26+ Automatic Scroll Edge Separation

public extension View {
    /// Applies Apple's recommended `.automatic` scroll edge effect for scroll views
    /// that genuinely pass beneath floating bars (`scroll-views.md › Scroll edge effects`).
    @ViewBuilder
    func forgeCueScrollEdge(_ edges: Edge.Set = .top) -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self.scrollEdgeEffectStyle(.automatic, for: edges)
        } else {
            self
        }
        #else
        self
        #endif
    }
}

// MARK: - Two-Layer Menu Bar Shell & Inset Card Surfaces

/// Luminous macOS 26/27 Menu Bar shell background.
///
/// Prevents Light Mode `MenuBarExtra(.window)` from turning into muddy `#7E7E80` grey
/// when opened over dark terminals/IDEs, while keeping genuine Liquid Glass translucency
/// and deep smoked obsidian contrast in Dark Mode.
public struct MenuBarShellBackground: View {
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init() {}

    public var body: some View {
        if reduceTransparency {
            Color(nsColor: .windowBackgroundColor)
        } else {
            ZStack {
                Rectangle()
                    .fill(.regularMaterial)
                if colorScheme == .light {
                    Color.white.opacity(0.46)
                } else {
                    Color(red: 0.08, green: 0.08, blue: 0.10).opacity(0.32)
                }
            }
        }
    }
}

/// Elevated rounded surface card for grouping notifications inside the Menu Bar
/// and presenting structured metadata in the Detail Reader (`liquid-glass.md › Content layer`).
public struct InsetSurfaceCard<Content: View>: View {
    private let cornerRadius: CGFloat
    private let content: () -> Content

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(cornerRadius: CGFloat = 12, @ViewBuilder content: @escaping () -> Content) {
        self.cornerRadius = cornerRadius
        self.content = content
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        let increased = (contrast == .increased)

        content()
            .background(cardFill, in: shape)
            .overlay(
                shape.strokeBorder(borderStyle(increased: increased), lineWidth: increased ? 1 : 0.5)
            )
            .shadow(
                color: colorScheme == .light ? Color.black.opacity(0.045) : Color.clear,
                radius: 2,
                x: 0,
                y: 1
            )
    }

    private var cardFill: Color {
        if reduceTransparency {
            return Color(nsColor: .controlBackgroundColor)
        }
        return colorScheme == .light
            ? Color.white.opacity(0.88)
            : Color.white.opacity(0.068)
    }

    private func borderStyle(increased: Bool) -> Color {
        if increased {
            return Color.primary.opacity(0.32)
        }
        return colorScheme == .light
            ? Color.black.opacity(0.075)
            : Color.white.opacity(0.10)
    }
}

// MARK: - Quiet Full-Width Lifted Segmented Track (No Loud Electric-Blue Block)

/// Calm, full-width segmented capsule modeled after macOS 26/27 Control Center & Linear.
///
/// Uses a luminous white lifted pill in Light Mode and a crisp frosted pill in Dark Mode
/// so scope selection harmonizes with the glass shell instead of screaming electric blue.
///
/// Motion invariant (`motion.md`): animation is scoped strictly to the pill glide inside this
/// control (`.animation(..., value: selection)`) — never `withAnimation` around the binding
/// write, which would otherwise leak spring transitions into the notification list below.
public struct QuietSegmentedControl<Option: Identifiable & Hashable>: View {
    let options: [Option]
    @Binding var selection: Option
    let title: (Option) -> String
    let badge: ((Option) -> Int?)?

    @State private var hoveredOption: Option?
    @Namespace private var activePillNamespace
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(
        options: [Option],
        selection: Binding<Option>,
        title: @escaping (Option) -> String,
        badge: ((Option) -> Int?)? = nil
    ) {
        self.options = options
        self._selection = selection
        self.title = title
        self.badge = badge
    }

    public var body: some View {
        let increased = (contrast == .increased)

        HStack(spacing: 2) {
            ForEach(options) { option in
                let isSelected = (selection == option)
                let isHovered = (hoveredOption == option)
                let count = badge?(option)

                Button {
                    selection = option
                } label: {
                    HStack(spacing: 4) {
                        Text(title(option))
                            .font(.system(size: 12, weight: isSelected ? .semibold : .medium))
                            .lineLimit(1)

                        if let count, count > 0 {
                            Text("\(count)")
                                .font(.system(size: 10.5, weight: .semibold).monospacedDigit())
                                .foregroundStyle(isSelected ? Color.secondary : Color.secondary.opacity(0.8))
                        }
                    }
                    .foregroundStyle(
                        isSelected
                            ? Color.primary
                            : (isHovered ? Color.primary.opacity(0.85) : Color.secondary)
                    )
                    .frame(maxWidth: .infinity)
                    .frame(height: 25)
                    .background {
                        if isSelected {
                            Capsule()
                                .fill(activePillFill)
                                .overlay(
                                    Capsule()
                                        .strokeBorder(
                                            activePillBorder(increased: increased),
                                            lineWidth: increased ? 1 : 0.5
                                        )
                                )
                                .shadow(
                                    color: colorScheme == .light ? Color.black.opacity(0.08) : Color.black.opacity(0.22),
                                    radius: 2,
                                    x: 0,
                                    y: 1
                                )
                                .matchedGeometryEffect(id: "activeScopePill", in: activePillNamespace)
                        }
                    }
                    .contentShape(Capsule())
                }
                .buttonStyle(.plain)
                .onHover { hovering in
                    hoveredOption = hovering ? option : (hoveredOption == option ? nil : hoveredOption)
                }
                .accessibilityAddTraits(isSelected ? [.isSelected] : [])
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.16), value: selection)
        .padding(2.5)
        .background(trackFill(increased: increased), in: Capsule())
        .overlay(
            Capsule()
                .strokeBorder(
                    increased ? Color.primary.opacity(0.28) : Color.primary.opacity(colorScheme == .dark ? 0.07 : 0.06),
                    lineWidth: increased ? 1 : 0.5
                )
        )
    }

    private var activePillFill: Color {
        if reduceTransparency {
            return Color(nsColor: .controlBackgroundColor)
        }
        return colorScheme == .light
            ? Color.white.opacity(0.96)
            : Color.white.opacity(0.16)
    }

    private func activePillBorder(increased: Bool) -> Color {
        if increased { return Color.primary.opacity(0.42) }
        return colorScheme == .light
            ? Color.black.opacity(0.06)
            : Color.white.opacity(0.16)
    }

    private func trackFill(increased: Bool) -> Color {
        if increased { return Color.primary.opacity(0.12) }
        return colorScheme == .light
            ? Color.black.opacity(0.065)
            : Color.white.opacity(0.075)
    }
}

// MARK: - Tactile Press Feedback & Consistent Hover Bar Controls

/// Crisp, zero-bounce press state for custom borderless macOS controls (`buttons.md › Best practices`).
public struct TactilePressButtonStyle: ButtonStyle {
    public init() {}

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(configuration.isPressed ? 0.65 : 1.0)
    }
}

/// Crisp macOS toolbar/header icon button with 28×28pt target, instant hover circle, and press state.
public struct TactileIconButton: View {
    let systemImage: String
    let isActive: Bool
    let isDisabled: Bool
    let helpText: String
    let action: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme

    public init(
        systemImage: String,
        isActive: Bool = false,
        isDisabled: Bool = false,
        helpText: String,
        action: @escaping () -> Void
    ) {
        self.systemImage = systemImage
        self.isActive = isActive
        self.isDisabled = isDisabled
        self.helpText = helpText
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(foregroundStyle)
                .frame(width: 28, height: 28)
                .background(hoverBackground, in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(TactilePressButtonStyle())
        .disabled(isDisabled)
        .opacity(isDisabled ? 0.4 : 1.0)
        .onHover { hovering in
            isHovered = hovering
        }
        .help(helpText)
        .accessibilityLabel(helpText)
    }

    private var foregroundStyle: Color {
        if isActive { return .accentColor }
        return isHovered ? .primary : .secondary
    }

    private var hoverBackground: Color {
        if isActive {
            return Color.accentColor.opacity(colorScheme == .dark ? 0.20 : 0.14)
        }
        guard isHovered, !isDisabled else { return .clear }
        return Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.08)
    }
}

/// Matching 28×28pt hover-circle label for borderless `Menu` triggers so every bar icon
/// responds identically to pointer hover (`pointing-devices.md › Customizing pointers`).
public struct HoverCircleMenuLabel: View {
    let systemImage: String
    let isActive: Bool

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme

    public init(systemImage: String, isActive: Bool = false) {
        self.systemImage = systemImage
        self.isActive = isActive
    }

    public var body: some View {
        Image(systemName: systemImage)
            .font(.system(size: 13, weight: .medium))
            .foregroundStyle(isActive ? Color.accentColor : (isHovered ? Color.primary : Color.secondary))
            .frame(width: 28, height: 28)
            .background(backgroundFill, in: Circle())
            .contentShape(Circle())
            .onHover { hovering in
                isHovered = hovering
            }
    }

    private var backgroundFill: Color {
        if isActive {
            return Color.accentColor.opacity(colorScheme == .dark ? 0.20 : 0.14)
        }
        guard isHovered else { return .clear }
        return Color.primary.opacity(colorScheme == .dark ? 0.12 : 0.08)
    }
}

/// Compact 24×24pt hover-circle icon button for inline row quick actions and repo batch headers.
/// Instant hover feedback (zero animation) + crisp press state (`motion.md`, `buttons.md`).
public struct CompactHoverIconButton: View {
    let systemImage: String
    let helpText: String
    var symbolSize: CGFloat = 11.5
    var symbolWeight: Font.Weight = .medium
    let action: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme

    public init(
        systemImage: String,
        helpText: String,
        symbolSize: CGFloat = 11.5,
        symbolWeight: Font.Weight = .medium,
        action: @escaping () -> Void
    ) {
        self.systemImage = systemImage
        self.helpText = helpText
        self.symbolSize = symbolSize
        self.symbolWeight = symbolWeight
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: symbolSize, weight: symbolWeight))
                .foregroundStyle(isHovered ? .primary : .secondary)
                .frame(width: 24, height: 24)
                .background(
                    isHovered
                        ? Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09)
                        : Color.clear,
                    in: Circle()
                )
                .contentShape(Circle())
        }
        .buttonStyle(TactilePressButtonStyle())
        .onHover { hovering in
            isHovered = hovering
        }
        .help(helpText)
        .accessibilityLabel(helpText)
    }
}

// MARK: - Calibrated Semantic Subject Icon Badge (26×26pt / 24×24pt)

/// Pre-attentive developer status anchor (Linear + Apple Reminders craft).
///
/// Adapts automatically when placed inside a focused blue `List` row via
/// `@Environment(\.backgroundProminence)` without breaking unfocused grey selection.
public struct SubjectIconBadge: View {
    let subjectType: String
    let state: String?
    let unread: Bool
    let monochrome: Bool
    var size: CGFloat = 26

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.backgroundProminence) private var backgroundProminence

    public init(
        subjectType: String,
        state: String?,
        unread: Bool,
        monochrome: Bool,
        size: CGFloat = 26
    ) {
        self.subjectType = subjectType
        self.state = state
        self.unread = unread
        self.monochrome = monochrome
        self.size = size
    }

    public var body: some View {
        let symbol = PresentationMapping.subjectSymbol(subjectType: subjectType, state: state)
        let semanticTint = PresentationMapping.subjectColor(
            subjectType: subjectType,
            state: state,
            monochrome: monochrome || !unread
        )
        let isProminentSelection = (backgroundProminence == .increased)

        ZStack {
            Circle()
                .fill(
                    isProminentSelection
                        ? Color.white.opacity(0.22)
                        : semanticTint.opacity(colorScheme == .dark ? 0.18 : 0.125)
                )

            Image(systemName: symbol)
                .font(.system(size: size * 0.48, weight: .semibold))
                .foregroundStyle(isProminentSelection ? Color.white : adjustedForeground(semanticTint))
        }
        .frame(width: size, height: size)
    }

    private func adjustedForeground(_ tint: Color) -> Color {
        guard !monochrome, unread else { return .secondary }
        // Slightly deepen semantic tints in Light Mode for crisp WCAG AA contrast on white cards
        return colorScheme == .light ? tint.mix(with: .black, by: 0.10) : tint
    }
}

// MARK: - Apple System Settings / Internet Accounts Rounded Badge

/// Crisp macOS 26/27 rounded-square tinted SF Symbol badge.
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

// MARK: - Cached Circular Avatar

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

// MARK: - Native macOS Grouped Contextual Banner (Replaces Web-Style Left-Bar Cards)

/// Calm, native macOS status banner for SSO prompts, errors, CI checks, and PR review status.
public struct NativeStatusBanner<TrailingContent: View, BottomContent: View>: View {
    let symbolName: String
    let tint: Color
    let title: String
    let subtitle: String?
    private let trailing: () -> TrailingContent
    private let bottom: () -> BottomContent

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(
        symbolName: String,
        tint: Color,
        title: String,
        subtitle: String? = nil,
        @ViewBuilder trailing: @escaping () -> TrailingContent = { EmptyView() },
        @ViewBuilder bottom: @escaping () -> BottomContent = { EmptyView() }
    ) {
        self.symbolName = symbolName
        self.tint = tint
        self.title = title
        self.subtitle = subtitle
        self.trailing = trailing
        self.bottom = bottom
    }

    public var body: some View {
        let increased = (contrast == .increased)
        let shape = RoundedRectangle(cornerRadius: 12, style: .continuous)

        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .center, spacing: 10) {
                ZStack {
                    Circle()
                        .fill(tint.opacity(colorScheme == .dark ? 0.20 : 0.14))
                    Image(systemName: symbolName)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(colorScheme == .light ? tint.mix(with: .black, by: 0.12) : tint)
                }
                .frame(width: 28, height: 28)

                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.body.weight(.semibold))
                        .foregroundStyle(.primary)
                        .fixedSize(horizontal: false, vertical: true)

                    if let subtitle, !subtitle.isEmpty {
                        Text(subtitle)
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }

                Spacer(minLength: 8)

                trailing()
            }

            bottom()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            Color(nsColor: .controlBackgroundColor),
            in: shape
        )
        .overlay(
            shape.strokeBorder(
                increased ? tint.opacity(0.6) : Color.primary.opacity(colorScheme == .dark ? 0.10 : 0.08),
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
