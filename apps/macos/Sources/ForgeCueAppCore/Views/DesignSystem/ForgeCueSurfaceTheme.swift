import AppKit
import ForgeCueFFI
import SwiftUI

// MARK: - macOS 26/27 Liquid Glass & Scroll Edge Primitives

public extension View {
    /// Applies Apple's native macOS 26/27 scroll edge effect to scroll views adjacent to chrome.
    @ViewBuilder
    func forgeCueScrollEdge(_ edges: Edge.Set = .top, soft: Bool = false) -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self.scrollEdgeEffectStyle(soft ? .soft : .automatic, for: edges)
        } else {
            self
        }
        #else
        self
        #endif
    }

    /// Prevents scrolled Settings forms from bleeding blurred content or vertical split seams
    /// behind the macOS 26/27 Settings `TabView` toolbar while keeping soft bottom edge fading.
    @ViewBuilder
    func forgeCueSettingsScrollChrome() -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self
                .scrollEdgeEffectHidden(true, for: .top)
                .scrollEdgeEffectStyle(.soft, for: .bottom)
                .clipped()
        } else {
            self
        }
        #else
        self
        #endif
    }

    /// Applies genuine macOS 26+ Liquid Glass `.regular` capsule material strictly to
    /// standalone floating functional overlays (toasts, active filter ribbons), with opaque/material
    /// fallbacks for Reduce Transparency and macOS 15 (`liquid-glass.md`).
    @ViewBuilder
    func forgeCueGlassCapsule(
        interactive: Bool = false,
        reduceTransparency: Bool = false,
        increasedContrast: Bool = false,
        colorScheme: ColorScheme = .light
    ) -> some View {
        if reduceTransparency {
            self
                .background(Color(nsColor: .controlBackgroundColor), in: Capsule())
                .overlay(
                    Capsule()
                        .strokeBorder(
                            Color.primary.opacity(increasedContrast ? 0.42 : 0.16),
                            lineWidth: increasedContrast ? 1 : 0.5
                        )
                )
        } else {
            #if compiler(>=6.2)
            if #available(macOS 26.0, *) {
                self.glassEffect(interactive ? .regular.interactive() : .regular, in: .capsule)
            } else {
                self
                    .background(.regularMaterial, in: Capsule())
                    .overlay(
                        Capsule()
                            .strokeBorder(
                                Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10),
                                lineWidth: 0.5
                            )
                    )
            }
            #else
            self
                .background(.regularMaterial, in: Capsule())
                .overlay(
                    Capsule()
                        .strokeBorder(
                            Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.10),
                            lineWidth: 0.5
                        )
                )
            #endif
        }
    }
}

// MARK: - Native Menu Bar Popover Shell & Borderless Soft Apple Modules

/// Preserves macOS 26/27 `MenuBarExtra(.window)`'s native Liquid Glass popover surface while
/// applying a subtle adaptive translucent wash so text and chrome remain legible over strongly
/// contrasting light or dark desktop wallpapers.
public struct MenuBarShellBackground: View {
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init() {}

    public var body: some View {
        if reduceTransparency {
            Color(nsColor: .windowBackgroundColor)
        } else {
            #if compiler(>=6.2)
            if #available(macOS 26.0, *) {
                colorScheme == .dark
                    ? Color.black.opacity(0.24)
                    : Color.white.opacity(0.24)
            } else {
                Rectangle().fill(.regularMaterial)
            }
            #else
            Rectangle().fill(.regularMaterial)
            #endif
        }
    }
}

/// Borderless translucent Apple module surface modeled on macOS 26/27 Calendar Info Popover
/// and Control Center (`16pt` concentric corners, luminous soft fill, zero grey outline box,
/// zero heavy drop shadow; reveals crisp border only under Increase Contrast).
public struct InsetSurfaceCard<Content: View>: View {
    private let cornerRadius: CGFloat
    private let content: Content

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(cornerRadius: CGFloat = 16, @ViewBuilder content: () -> Content) {
        self.cornerRadius = cornerRadius
        self.content = content()
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        let increased = (contrast == .increased)

        content
            .background(cardFill, in: shape)
            .overlay {
                if increased {
                    shape.strokeBorder(Color.primary.opacity(0.38), lineWidth: 1)
                } else if colorScheme == .dark && !reduceTransparency {
                    shape.strokeBorder(Color.white.opacity(0.11), lineWidth: 0.5)
                }
            }
    }

    private var cardFill: Color {
        if reduceTransparency {
            return Color(nsColor: .controlBackgroundColor)
        }
        return colorScheme == .light
            ? Color.white.opacity(0.76)
            : Color(red: 0.13, green: 0.135, blue: 0.15, opacity: 0.62)
    }
}

/// Borderless soft grouped surface modeled on macOS 26/27 Apple Passwords and System Settings
/// (`#F5F5F7` soft fill on `#FFFFFF` canvas in Light Mode; subtle elevated slate in Dark Mode).
public struct AppleDetailGroupSurface<Content: View>: View {
    private let cornerRadius: CGFloat
    private let content: Content

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(cornerRadius: CGFloat = 14, @ViewBuilder content: () -> Content) {
        self.cornerRadius = cornerRadius
        self.content = content()
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        let increased = (contrast == .increased)

        content
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(surfaceFill, in: shape)
            .overlay {
                if increased {
                    shape.strokeBorder(Color.primary.opacity(0.32), lineWidth: 1)
                } else if colorScheme == .dark {
                    shape.strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5)
                }
            }
    }

    private var surfaceFill: Color {
        colorScheme == .light
            ? Color.primary.opacity(0.036)
            : Color.white.opacity(0.055)
    }
}

// MARK: - Apple Mail macOS 26/27 Unified Capsule Segmented Control

/// Unified macOS segmented pill bar inside a single translucent capsule track:
/// active segment glides as an elevated crisp pill (white in Light Mode, luminous
/// translucent glass in Dark Mode) instead of disconnected flat color blocks.
public struct MailCategoryCapsuleBar<Option: Identifiable & Hashable>: View {
    let options: [Option]
    @Binding var selection: Option
    let symbol: (Option) -> String
    let title: (Option) -> String
    let count: (Option) -> Int

    @State private var hoveredOption: Option?
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(
        options: [Option],
        selection: Binding<Option>,
        symbol: @escaping (Option) -> String,
        title: @escaping (Option) -> String,
        count: @escaping (Option) -> Int
    ) {
        self.options = options
        self._selection = selection
        self.symbol = symbol
        self.title = title
        self.count = count
    }

    public var body: some View {
        let increased = (contrast == .increased)

        HStack(spacing: 2) {
            ForEach(options) { option in
                let isSelected = (selection == option)
                let isHovered = (hoveredOption == option)
                let itemCount = count(option)

                Button {
                    selection = option
                } label: {
                    HStack(spacing: 4.5) {
                        Image(systemName: symbol(option))
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(isSelected ? Color.accentColor : Color.secondary)

                        Text(title(option))
                            .font(.callout.weight(isSelected ? .semibold : .medium))
                            .lineLimit(1)

                        if itemCount > 0 {
                            Text("\(itemCount)")
                                .font(.caption.weight(.semibold).monospacedDigit())
                                .foregroundStyle(
                                    isSelected
                                        ? Color.accentColor.opacity(0.90)
                                        : Color.secondary
                                )
                        }
                    }
                    .foregroundStyle(isSelected ? Color.primary : (isHovered ? Color.primary : Color.primary.opacity(0.74)))
                    .frame(maxWidth: .infinity)
                    .frame(height: 26)
                    .padding(.horizontal, 8)
                    .background(
                        segmentFill(isSelected: isSelected, isHovered: isHovered),
                        in: Capsule()
                    )
                    .overlay {
                        if isSelected {
                            Capsule()
                                .strokeBorder(
                                    colorScheme == .dark
                                        ? Color.white.opacity(0.16)
                                        : Color.black.opacity(increased ? 0.20 : 0.06),
                                    lineWidth: increased ? 1 : 0.5
                                )
                        }
                    }
                    .shadow(
                        color: isSelected
                            ? Color.black.opacity(colorScheme == .dark ? 0.24 : 0.08)
                            : .clear,
                        radius: 2.5,
                        y: 1
                    )
                    .contentShape(Capsule())
                }
                .buttonStyle(TactilePressButtonStyle())
                .onHover { hovering in
                    hoveredOption = hovering ? option : (hoveredOption == option ? nil : hoveredOption)
                }
                .accessibilityAddTraits(isSelected ? [.isSelected] : [])
            }
        }
        .padding(3)
        .background(
            colorScheme == .dark
                ? Color.white.opacity(0.07)
                : Color.primary.opacity(0.06),
            in: Capsule()
        )
        .overlay {
            if increased {
                Capsule().strokeBorder(Color.primary.opacity(0.28), lineWidth: 1)
            } else if colorScheme == .dark {
                Capsule().strokeBorder(Color.white.opacity(0.09), lineWidth: 0.5)
            }
        }
    }

    private func segmentFill(isSelected: Bool, isHovered: Bool) -> Color {
        if isSelected {
            return colorScheme == .dark
                ? Color(red: 0.24, green: 0.25, blue: 0.29, opacity: 0.92)
                : Color.white
        }
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.06 : 0.04)
        }
        return .clear
    }
}

// MARK: - Apple Reminders / Passwords Sidebar Smart Tile

/// Signature macOS 26/27 Reminders & Passwords sidebar smart tile (`14pt` continuous corners).
///
/// Unselected: soft surface tile with solid system-color icon circle + bold rounded count + label.
/// Selected: full tile illuminates in the tile's Apple system color while the leading circle
/// inverts to crisp white with a tinted glyph (matching Apple Passwords `Security` & Reminders).
public struct SidebarSmartTile: View {
    let title: String
    let symbolName: String
    let tint: Color
    let count: Int
    let isSelected: Bool
    let action: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.self) private var environment
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(
        title: String,
        symbolName: String,
        tint: Color,
        count: Int,
        isSelected: Bool,
        action: @escaping () -> Void
    ) {
        self.title = title
        self.symbolName = symbolName
        self.tint = tint
        self.count = count
        self.isSelected = isSelected
        self.action = action
    }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
        let increased = (contrast == .increased)
        let resolved = tint.resolve(in: environment)
        let r = Double(resolved.red)
        let g = Double(resolved.green)
        let b = Double(resolved.blue)
        let topRgb = PresentationMapping.accessibleWhiteTextRgb(
            red: r,
            green: g,
            blue: b,
            targetContrast: 4.7
        )
        let concreteTint = Color(
            .sRGB,
            red: r,
            green: g,
            blue: b,
            opacity: Double(resolved.opacity)
        )
        let selectedTop = Color(
            .sRGB,
            red: topRgb.red,
            green: topRgb.green,
            blue: topRgb.blue,
            opacity: 1.0
        )
        let selectedBottom = Color(
            .sRGB,
            red: topRgb.red * 0.88,
            green: topRgb.green * 0.88,
            blue: topRgb.blue * 0.88,
            opacity: 1.0
        )
        let pureWhite = Color(.sRGB, white: 1.0, opacity: 1.0)

        Button(action: action) {
            VStack(alignment: .leading, spacing: 7) {
                HStack(alignment: .center) {
                    // Isolated offscreen badge with concrete non-vibrant sRGB colors so
                    // List(.sidebar) NSVisualEffectView vibrancy in Dark Mode never washes
                    // out the selected glyph inside the white circle.
                    ZStack {
                        Circle()
                            .fill(isSelected ? pureWhite : concreteTint)
                        Image(systemName: symbolName)
                            .symbolRenderingMode(.monochrome)
                            .font(.system(size: 12, weight: .bold))
                            .foregroundStyle(isSelected ? selectedTop : pureWhite)
                    }
                    .frame(width: 24, height: 24)
                    .drawingGroup()

                    Spacer(minLength: 4)

                    Text("\(count)")
                        .font(.system(size: 17, weight: .bold, design: .rounded).monospacedDigit())
                        .foregroundStyle(countColor)
                        .lineLimit(1)
                }

                Text(title)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(isSelected ? Color.white : Color.primary.opacity(0.78))
                    .lineLimit(1)
                    .minimumScaleFactor(0.74)
                    .allowsTightening(true)
            }
            .padding(.horizontal, 8.5)
            .padding(.vertical, 9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background {
                if isSelected {
                    shape.fill(
                        LinearGradient(
                            colors: [selectedTop, selectedBottom],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        )
                    )
                } else {
                    shape.fill(unselectedFill)
                }
            }
            .overlay {
                if increased && !isSelected {
                    shape.strokeBorder(Color.primary.opacity(0.32), lineWidth: 1)
                } else if colorScheme == .dark && !isSelected {
                    shape.strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5)
                }
            }
            .contentShape(shape)
        }
        .buttonStyle(TactilePressButtonStyle())
        .onHover { hovering in
            isHovered = hovering
        }
        .accessibilityLabel("\(title), \(count)")
        .accessibilityAddTraits(isSelected ? [.isSelected] : [])
    }

    private var unselectedFill: Color {
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09)
        }
        return Color.primary.opacity(colorScheme == .dark ? 0.085 : 0.055)
    }

    private var countColor: Color {
        if isSelected { return .white }
        return count > 0 ? .primary : Color.primary.opacity(colorScheme == .dark ? 0.38 : 0.30)
    }
}

// MARK: - Tactile Press Feedback & Apple Popover Circular / Capsule Controls

/// Crisp, zero-bounce press state for custom macOS controls (`buttons.md › Best practices`).
public struct TactilePressButtonStyle: ButtonStyle {
    public init() {}

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(configuration.isPressed ? 0.68 : 1.0)
    }
}

/// Circular macOS 26/27 popover icon button (`28×28pt`) with a soft translucent circle plate
/// matching Control Center & Calendar popovers (zero bare hairline floating glyphs).
public struct PopoverCircleActionButton: View {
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
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundStyle(foregroundStyle)
                .frame(width: 28, height: 28)
                .background(circleFill, in: Circle())
                .overlay {
                    if colorScheme == .dark && !isActive {
                        Circle().strokeBorder(Color.white.opacity(0.10), lineWidth: 0.5)
                    }
                }
                .contentShape(Circle())
        }
        .buttonStyle(TactilePressButtonStyle())
        .disabled(isDisabled)
        .opacity(isDisabled ? 0.42 : 1.0)
        .onHover { hovering in
            isHovered = hovering
        }
        .help(helpText)
        .accessibilityLabel(helpText)
    }

    private var foregroundStyle: Color {
        if isActive { return .white }
        return isHovered ? .primary : Color.primary.opacity(0.82)
    }

    private var circleFill: Color {
        if isActive { return .accentColor }
        if isHovered && !isDisabled {
            return colorScheme == .dark
                ? Color(red: 0.22, green: 0.23, blue: 0.26, opacity: 0.80)
                : Color.primary.opacity(0.12)
        }
        return colorScheme == .dark
            ? Color(red: 0.14, green: 0.15, blue: 0.17, opacity: 0.62)
            : Color.primary.opacity(0.065)
    }
}

/// Wrapper around borderless `Menu` so the `28×28pt` soft circular macOS 26/27 popover button
/// plate sits *outside* the `Menu` label (AppKit `.borderlessButton` strips backgrounds placed
/// inside `Menu`'s label view).
public struct PopoverCircleMenuButton<MenuContent: View>: View {
    let systemImage: String
    let isActive: Bool
    let helpText: String
    private let menuContent: MenuContent

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme

    public init(
        systemImage: String,
        isActive: Bool = false,
        helpText: String,
        @ViewBuilder content: () -> MenuContent
    ) {
        self.systemImage = systemImage
        self.isActive = isActive
        self.helpText = helpText
        self.menuContent = content()
    }

    public var body: some View {
        Menu {
            menuContent
        } label: {
            Color.clear
                .frame(width: 28, height: 28)
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .frame(width: 28, height: 28)
        .clipped()
        .background(circleFill, in: Circle())
        .overlay {
            Image(systemName: systemImage)
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundStyle(isActive ? Color.white : (isHovered ? Color.primary : Color.primary.opacity(0.76)))
                .allowsHitTesting(false)
        }
        .overlay {
            if colorScheme == .dark && !isActive {
                Circle().strokeBorder(Color.white.opacity(0.10), lineWidth: 0.5)
            }
        }
        .contentShape(Circle())
        .onHover { hovering in
            isHovered = hovering
        }
        .help(helpText)
        .accessibilityLabel(helpText)
    }

    private var circleFill: Color {
        if isActive { return .accentColor }
        if isHovered {
            return colorScheme == .dark
                ? Color(red: 0.22, green: 0.23, blue: 0.26, opacity: 0.80)
                : Color.primary.opacity(0.12)
        }
        return colorScheme == .dark
            ? Color(red: 0.14, green: 0.15, blue: 0.17, opacity: 0.62)
            : Color.primary.opacity(0.065)
    }
}

/// Soft capsule button modeled on macOS 26/27 Calendar Info Popover (`Show` / `Send`)
/// and Apple Passwords action pills (`Change Password on Website…`).
public struct AppleCapsuleActionButton<LabelContent: View>: View {
    let prominent: Bool
    let destructive: Bool
    let compact: Bool
    let isDisabled: Bool
    let action: () -> Void
    private let label: LabelContent

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme

    public init(
        prominent: Bool = false,
        destructive: Bool = false,
        compact: Bool = false,
        isDisabled: Bool = false,
        action: @escaping () -> Void,
        @ViewBuilder label: () -> LabelContent
    ) {
        self.prominent = prominent
        self.destructive = destructive
        self.compact = compact
        self.isDisabled = isDisabled
        self.action = action
        self.label = label()
    }

    public var body: some View {
        Button(action: action) {
            label
                .font(compact ? .system(size: 11.5, weight: .medium) : .callout.weight(.medium))
                .foregroundStyle(foregroundStyle)
                .padding(.horizontal, compact ? 8 : 11)
                .frame(height: compact ? 24 : 28)
                .background(backgroundFill, in: Capsule())
                .overlay {
                    if !prominent && colorScheme == .dark {
                        Capsule().strokeBorder(
                            destructive ? Color.red.opacity(0.32) : Color.white.opacity(0.10),
                            lineWidth: 0.5
                        )
                    }
                }
                .contentShape(Capsule())
        }
        .buttonStyle(TactilePressButtonStyle())
        .disabled(isDisabled)
        .opacity(isDisabled ? 0.45 : 1.0)
        .onHover { hovering in
            isHovered = hovering
        }
    }

    private var foregroundStyle: Color {
        if prominent { return .white }
        if destructive {
            return colorScheme == .dark
                ? Color.red.mix(with: .white, by: 0.22)
                : Color.red.mix(with: .black, by: 0.08)
        }
        return isHovered ? .primary : Color.primary.opacity(0.88)
    }

    private var backgroundFill: Color {
        if prominent {
            return isHovered ? Color.accentColor.opacity(0.88) : Color.accentColor
        }
        if destructive {
            if isHovered && !isDisabled {
                return Color.red.opacity(colorScheme == .dark ? 0.28 : 0.16)
            }
            return Color.red.opacity(colorScheme == .dark ? 0.18 : 0.10)
        }
        if isHovered && !isDisabled {
            return colorScheme == .dark
                ? Color(red: 0.22, green: 0.23, blue: 0.26, opacity: 0.84)
                : Color.primary.opacity(0.12)
        }
        return colorScheme == .dark
            ? Color(red: 0.15, green: 0.16, blue: 0.19, opacity: 0.68)
            : Color.primary.opacity(0.068)
    }
}

/// Compact 24×24pt hover-circle icon button for inline row quick actions and repo batch headers.
/// Instant hover feedback (zero animation) + crisp press state (`motion.md`, `buttons.md`).
public struct CompactHoverIconButton: View {
    let systemImage: String
    let helpText: String
    var symbolSize: CGFloat = 11.5
    var symbolWeight: Font.Weight = .medium
    var tint: Color? = nil
    let action: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme

    public init(
        systemImage: String,
        helpText: String,
        symbolSize: CGFloat = 11.5,
        symbolWeight: Font.Weight = .medium,
        tint: Color? = nil,
        action: @escaping () -> Void
    ) {
        self.systemImage = systemImage
        self.helpText = helpText
        self.symbolSize = symbolSize
        self.symbolWeight = symbolWeight
        self.tint = tint
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: symbolSize, weight: symbolWeight))
                .foregroundStyle(resolvedForeground)
                .frame(width: 24, height: 24)
                .background(
                    isHovered
                        ? (tint ?? Color.primary).opacity(colorScheme == .dark ? 0.18 : 0.10)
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

    private var resolvedForeground: Color {
        if let tint {
            return colorScheme == .dark ? tint.mix(with: .white, by: 0.18) : tint
        }
        return isHovered ? .primary : .secondary
    }
}

// MARK: - Apple Control Center / Reminders Solid Circular Subject Badge

/// Authentic Apple first-party circular icon badge matching Control Center and Reminders:
/// solid Apple system color fill with a crisp white SF Symbol for active unread items, and
/// a quiet muted circular fill for read or monochrome items.
///
/// Adapts automatically when placed inside a focused blue `List` row via
/// `@Environment(\.backgroundProminence)` without breaking unfocused grey selection.
public struct SubjectIconBadge: View {
    let subjectType: String
    let state: String?
    let unread: Bool
    let monochrome: Bool
    var size: CGFloat = 28

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.backgroundProminence) private var backgroundProminence

    public init(
        subjectType: String,
        state: String?,
        unread: Bool,
        monochrome: Bool,
        size: CGFloat = 28
    ) {
        self.subjectType = subjectType
        self.state = state
        self.unread = unread
        self.monochrome = monochrome
        self.size = size
    }

    public var body: some View {
        let symbol = PresentationMapping.subjectSymbol(subjectType: subjectType, state: state)
        let isProminentSelection = (backgroundProminence == .increased)
        let isActiveColored = unread && !monochrome
        let semanticTint = PresentationMapping.subjectColor(
            subjectType: subjectType,
            state: state,
            monochrome: !isActiveColored
        )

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
            return Color.white.opacity(0.24)
        }
        if isActiveColored {
            return semanticTint
        }
        return Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09)
    }

    private func glyphColor(isProminentSelection: Bool, isActiveColored: Bool) -> Color {
        if isProminentSelection || isActiveColored {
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
                shape
                    .fill(
                        LinearGradient(
                            colors: [
                                tint.mix(with: .white, by: colorScheme == .dark ? 0.12 : 0.14),
                                tint,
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

/// Circular actor / account avatar backed by bounded `AvatarImageCache` with instant monogram fallback.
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
        ZStack {
            Circle()
                .fill(
                    LinearGradient(
                        colors: [
                            tint.mix(with: .white, by: colorScheme == .dark ? 0.12 : 0.14),
                            tint,
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )

            if let fallbackSymbol {
                Image(systemName: fallbackSymbol)
                    .font(.system(size: size * 0.44, weight: .semibold))
                    .foregroundStyle(.white)
            } else if PresentationMapping.isIpOrHostAddress(seed) {
                Image(systemName: "server.rack")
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

// MARK: - Native macOS Grouped Contextual Status Banner (Borderless Soft Surface)

/// Calm, native macOS status card for SSO prompts, errors, CI checks, and PR review status.
public struct NativeStatusBanner<TrailingContent: View, BottomContent: View>: View {
    let symbolName: String
    let tint: Color
    let title: String
    let subtitle: String?
    private let trailing: () -> TrailingContent
    private let bottom: () -> BottomContent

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
        AppleDetailGroupSurface(cornerRadius: 12) {
            VStack(alignment: .leading, spacing: 9) {
                HStack(alignment: .center, spacing: 10) {
                    Image(systemName: symbolName)
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(tint)
                        .frame(width: 22, height: 22)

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
        }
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
                proposal: ProposedViewSize(width: clampedW, height: natural.height)
            )
            currentX += clampedW + spacing
            rowHeight = max(rowHeight, natural.height)
        }
    }
}
