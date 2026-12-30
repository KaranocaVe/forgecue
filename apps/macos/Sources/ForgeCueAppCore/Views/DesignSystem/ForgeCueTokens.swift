import AppKit
import SwiftUI

// MARK: - Apple Mail macOS 26/27 Unified Capsule Segmented Control

/// Unified macOS segmented pill bar inside a single translucent capsule track.
/// Adapts dynamically to Dynamic Type (`minHeight` + vertical padding), Reduce Transparency,
/// Increase Contrast, and window deactivation (`onHover` reset).
public struct MailCategoryCapsuleBar<Option: Identifiable & Hashable>: View {
    let options: [Option]
    @Binding var selection: Option
    let symbol: (Option) -> String
    let title: (Option) -> String
    let count: (Option) -> Int

    @State private var hoveredOption: Option?
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState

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
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(
                                isSelected
                                    ? (colorScheme == .dark ? Color.primary : Color.accentColor)
                                    : Color.secondary
                            )
                            .accessibilityHidden(true)

                        Text(title(option))
                            .font(.callout.weight(isSelected ? .semibold : .medium))
                            .lineLimit(1)
                            .minimumScaleFactor(0.80)
                            .allowsTightening(true)

                        if itemCount > 0 {
                            Text("\(itemCount)")
                                .font(.caption.weight(.semibold).monospacedDigit())
                                .foregroundStyle(
                                    isSelected
                                        ? (colorScheme == .dark ? Color.primary.opacity(0.84) : Color.accentColor)
                                        : Color.secondary
                                )
                                .fixedSize()
                        }
                    }
                    .foregroundStyle(isSelected ? Color.primary : (isHovered ? Color.primary : Color.primary.opacity(0.78)))
                    .frame(maxWidth: .infinity, minHeight: 26)
                    .padding(.horizontal, 7)
                    .padding(.vertical, 3)
                    .background(
                        segmentFill(isSelected: isSelected, isHovered: isHovered),
                        in: Capsule()
                    )
                    .overlay {
                        if isSelected {
                            Capsule()
                                .strokeBorder(
                                    colorScheme == .dark
                                        ? Color.white.opacity(increased ? 0.42 : 0.16)
                                        : Color.black.opacity(increased ? 0.36 : 0.06),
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
                .accessibilityLabel(itemCount > 0 ? "\(title(option)), \(itemCount)" : title(option))
                .accessibilityAddTraits(isSelected ? [.isSelected] : [])
            }
        }
        .padding(3)
        .background(
            reduceTransparency
                ? Color(nsColor: .underPageBackgroundColor)
                : (colorScheme == .dark ? Color.white.opacity(0.07) : Color.primary.opacity(0.06)),
            in: Capsule()
        )
        .overlay {
            if increased {
                Capsule().strokeBorder(Color.primary.opacity(0.38), lineWidth: 1)
            } else if colorScheme == .dark {
                Capsule().strokeBorder(Color.white.opacity(0.09), lineWidth: 0.5)
            }
        }
        .onChange(of: controlActiveState) { _, state in
            if state != .key { hoveredOption = nil }
        }
        .onDisappear { hoveredOption = nil }
    }

    private func segmentFill(isSelected: Bool, isHovered: Bool) -> Color {
        if isSelected {
            if reduceTransparency {
                return Color(nsColor: .controlBackgroundColor)
            }
            return colorScheme == .dark
                ? Color(nsColor: .controlColor).opacity(0.92)
                : Color(nsColor: .controlBackgroundColor)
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
/// Avoids `@Environment(\.self)` and `.drawingGroup()` so window focus changes never re-rasterize
/// Metal layers across the sidebar; calibrates WCAG white-text contrast for BOTH selected tiles
/// and unselected icon circles, and uses semantic typography so Dynamic Type scales naturally.
public struct SidebarSmartTile: View {
    let title: String
    let symbolName: String
    let tint: Color
    let count: Int
    let isSelected: Bool
    let action: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState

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
        let accessibleTint = Self.accessibleTileColor(for: tint, colorScheme: colorScheme)
        let selectedBottom = accessibleTint.mix(with: .black, by: 0.12)

        Button(action: action) {
            VStack(alignment: .leading, spacing: 7) {
                HStack(alignment: .center) {
                    ZStack {
                        Circle()
                            .fill(isSelected ? Color.white : accessibleTint)
                        Image(systemName: symbolName)
                            .symbolRenderingMode(.monochrome)
                            .font(.caption.weight(.bold))
                            .foregroundStyle(isSelected ? accessibleTint : Color.white)
                    }
                    .frame(width: 24, height: 24)
                    .accessibilityHidden(true)

                    Spacer(minLength: 4)

                    Text(count > 999 ? "999+" : "\(count)")
                        .font(.headline.weight(.bold).monospacedDigit())
                        .foregroundStyle(countColor)
                        .lineLimit(1)
                        .minimumScaleFactor(0.72)
                }

                Text(title)
                    .font(.callout.weight(.semibold))
                    .foregroundStyle(isSelected ? Color.white : Color.primary.opacity(0.82))
                    .lineLimit(1)
                    .minimumScaleFactor(0.76)
                    .allowsTightening(true)
            }
            .padding(.horizontal, 8.5)
            .padding(.vertical, 9)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background {
                if isSelected {
                    shape.fill(
                        LinearGradient(
                            colors: [accessibleTint, selectedBottom],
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
                    shape.strokeBorder(Color.primary.opacity(0.40), lineWidth: 1)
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
        .onChange(of: controlActiveState) { _, state in
            if state != .key { isHovered = false }
        }
        .onDisappear { isHovered = false }
        .accessibilityLabel("\(title), \(count)")
        .accessibilityAddTraits(isSelected ? [.isSelected] : [])
    }

    private var unselectedFill: Color {
        if reduceTransparency {
            return isHovered
                ? Color(nsColor: .selectedControlColor).opacity(0.22)
                : Color(nsColor: .controlBackgroundColor)
        }
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09)
        }
        return Color.primary.opacity(colorScheme == .dark ? 0.085 : 0.055)
    }

    private var countColor: Color {
        if isSelected { return .white }
        if count > 0 { return .primary }
        if contrast == .increased {
            return Color.primary.opacity(colorScheme == .dark ? 0.84 : 0.78)
        }
        return Color.primary.opacity(colorScheme == .dark ? 0.66 : 0.62)
    }

    /// Deterministic WCAG >= 4.7:1 white-foreground sRGB channels matching Apple system hues
    /// without subscribing the sidebar to `@Environment(\.self)`.
    nonisolated static func accessibleTileRgb(
        for tint: Color,
        colorScheme: ColorScheme
    ) -> (red: Double, green: Double, blue: Double) {
        let _ = colorScheme
        let baseRgb: (Double, Double, Double) = switch tint {
        case .blue: (0.0, 112.0 / 255.0, 240.0 / 255.0)
        case .cyan: (0.0, 146.0 / 255.0, 206.0 / 255.0)
        case .orange: (224.0 / 255.0, 112.0 / 255.0, 0.0)
        case .indigo: (88.0 / 255.0, 86.0 / 255.0, 214.0 / 255.0)
        case .red: (218.0 / 255.0, 44.0 / 255.0, 38.0 / 255.0)
        case .teal: (0.0, 134.0 / 255.0, 152.0 / 255.0)
        case .green: (26.0 / 255.0, 146.0 / 255.0, 62.0 / 255.0)
        case .purple: (146.0 / 255.0, 64.0 / 255.0, 204.0 / 255.0)
        case .pink: (214.0 / 255.0, 36.0 / 255.0, 102.0 / 255.0)
        case .yellow: (196.0 / 255.0, 134.0 / 255.0, 0.0)
        case .mint: (0.0, 152.0 / 255.0, 124.0 / 255.0)
        case .gray, .secondary: (106.0 / 255.0, 112.0 / 255.0, 122.0 / 255.0)
        default: (106.0 / 255.0, 112.0 / 255.0, 122.0 / 255.0)
        }
        return PresentationMapping.accessibleWhiteTextRgb(
            red: baseRgb.0,
            green: baseRgb.1,
            blue: baseRgb.2,
            targetContrast: 4.7
        )
    }

    /// Deterministic WCAG >= 4.7:1 white-foreground tile colors matching Apple system hues
    /// without subscribing the sidebar to `@Environment(\.self)`.
    static func accessibleTileColor(for tint: Color, colorScheme: ColorScheme) -> Color {
        let adjusted = accessibleTileRgb(for: tint, colorScheme: colorScheme)
        return Color(.sRGB, red: adjusted.red, green: adjusted.green, blue: adjusted.blue, opacity: 1.0)
    }
}

// MARK: - Apple Popover Circular & Capsule Controls

/// Circular macOS 26/27 popover icon button (`28×28pt`) honoring Reduce Transparency,
/// Increase Contrast, accent-color text legibility, and live hover cleanup.
public struct PopoverCircleActionButton: View {
    let systemImage: String
    let isActive: Bool
    let isDisabled: Bool
    let helpText: String
    let accessibilityLabelText: String
    let accessibilityValueText: String?
    let action: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState

    public init(
        systemImage: String,
        isActive: Bool = false,
        isDisabled: Bool = false,
        helpText: String,
        accessibilityLabel: String? = nil,
        accessibilityValue: String? = nil,
        action: @escaping () -> Void
    ) {
        self.systemImage = systemImage
        self.isActive = isActive
        self.isDisabled = isDisabled
        self.helpText = helpText
        self.accessibilityLabelText = accessibilityLabel ?? helpText
        self.accessibilityValueText = accessibilityValue
        self.action = action
    }

    public var body: some View {
        let increased = (contrast == .increased)

        Button(action: action) {
            Image(systemName: systemImage)
                .font(.callout.weight(.semibold))
                .foregroundStyle(foregroundStyle)
                .frame(width: 28, height: 28)
                .background(circleFill, in: Circle())
                .overlay {
                    if increased && !isActive {
                        Circle().strokeBorder(Color.primary.opacity(0.42), lineWidth: 1)
                    } else if colorScheme == .dark && !isActive {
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
        .onChange(of: controlActiveState) { _, state in
            if state != .key { isHovered = false }
        }
        .onDisappear { isHovered = false }
        .help(helpText)
        .accessibilityLabel(accessibilityLabelText)
        .accessibilityValue(accessibilityValueText ?? "")
    }

    private var foregroundStyle: Color {
        if isActive { return Color(nsColor: .alternateSelectedControlTextColor) }
        return isHovered ? .primary : Color.primary.opacity(0.84)
    }

    private var circleFill: Color {
        if isActive { return .accentColor }
        if reduceTransparency {
            return isHovered && !isDisabled
                ? Color(nsColor: .selectedControlColor).opacity(0.24)
                : Color(nsColor: .controlColor)
        }
        if isHovered && !isDisabled {
            return colorScheme == .dark
                ? Color(nsColor: .controlColor).opacity(0.88)
                : Color.primary.opacity(0.12)
        }
        return colorScheme == .dark
            ? Color(nsColor: .controlBackgroundColor).opacity(0.72)
            : Color.primary.opacity(0.065)
    }
}

/// Wrapper around borderless `Menu` with accessible labeling (`voiceover.md`), hidden overlay glyph,
/// Reduce Transparency & Increase Contrast adaptation, and automatic hover reset on menu close.
public struct PopoverCircleMenuButton<MenuContent: View>: View {
    let systemImage: String
    let isActive: Bool
    let helpText: String
    let accessibilityLabelText: String
    let accessibilityValueText: String?
    private let menuContent: MenuContent

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState

    public init(
        systemImage: String,
        isActive: Bool = false,
        helpText: String,
        accessibilityLabel: String? = nil,
        accessibilityValue: String? = nil,
        @ViewBuilder content: () -> MenuContent
    ) {
        self.systemImage = systemImage
        self.isActive = isActive
        self.helpText = helpText
        self.accessibilityLabelText = accessibilityLabel ?? helpText
        self.accessibilityValueText = accessibilityValue
        self.menuContent = content()
    }

    public var body: some View {
        let increased = (contrast == .increased)

        Menu {
            menuContent
        } label: {
            Color.clear
                .frame(width: 28, height: 28)
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .accessibilityLabel(accessibilityLabelText)
        .accessibilityValue(accessibilityValueText ?? "")
        .frame(width: 28, height: 28)
        .clipped()
        .background(circleFill, in: Circle())
        .overlay {
            Image(systemName: systemImage)
                .font(.callout.weight(.semibold))
                .foregroundStyle(
                    isActive
                        ? Color(nsColor: .alternateSelectedControlTextColor)
                        : (isHovered ? Color.primary : Color.primary.opacity(0.80))
                )
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
        .overlay {
            if increased && !isActive {
                Circle().strokeBorder(Color.primary.opacity(0.42), lineWidth: 1)
            } else if colorScheme == .dark && !isActive {
                Circle().strokeBorder(Color.white.opacity(0.10), lineWidth: 0.5)
            }
        }
        .contentShape(Circle())
        .onHover { hovering in
            isHovered = hovering
        }
        .onChange(of: controlActiveState) { _, state in
            if state != .key { isHovered = false }
        }
        .onDisappear { isHovered = false }
        .help(helpText)
    }

    private var circleFill: Color {
        if isActive { return .accentColor }
        if reduceTransparency {
            return isHovered
                ? Color(nsColor: .selectedControlColor).opacity(0.24)
                : Color(nsColor: .controlColor)
        }
        if isHovered {
            return colorScheme == .dark
                ? Color(nsColor: .controlColor).opacity(0.88)
                : Color.primary.opacity(0.12)
        }
        return colorScheme == .dark
            ? Color(nsColor: .controlBackgroundColor).opacity(0.72)
            : Color.primary.opacity(0.065)
    }
}

/// Soft capsule button adapting dynamically to Dynamic Type (`minHeight`), Reduce Transparency,
/// Increase Contrast, and macOS Accent Color contrast (`alternateSelectedControlTextColor`).
public struct AppleCapsuleActionButton<LabelContent: View>: View {
    let prominent: Bool
    let destructive: Bool
    let compact: Bool
    let isDisabled: Bool
    let action: () -> Void
    private let label: LabelContent

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.controlActiveState) private var controlActiveState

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
        let increased = (contrast == .increased)

        Button(action: action) {
            label
                .font(compact ? .caption.weight(.medium) : .callout.weight(.medium))
                .foregroundStyle(foregroundStyle)
                .padding(.horizontal, compact ? 9 : 12)
                .padding(.vertical, compact ? 4 : 5)
                .frame(minHeight: compact ? 24 : 28)
                .background(backgroundFill, in: Capsule())
                .overlay {
                    if increased && !prominent {
                        Capsule().strokeBorder(
                            destructive ? Color.red.opacity(0.65) : Color.primary.opacity(0.42),
                            lineWidth: 1
                        )
                    } else if !prominent && colorScheme == .dark {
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
        .onChange(of: controlActiveState) { _, state in
            if state != .key { isHovered = false }
        }
        .onDisappear { isHovered = false }
    }

    private var foregroundStyle: Color {
        if prominent { return Color(nsColor: .alternateSelectedControlTextColor) }
        if destructive {
            return colorScheme == .dark
                ? Color.red.mix(with: .white, by: 0.24)
                : Color.red.mix(with: .black, by: 0.10)
        }
        return isHovered ? .primary : Color.primary.opacity(0.88)
    }

    private var backgroundFill: Color {
        if prominent {
            return isHovered ? Color.accentColor.opacity(0.88) : Color.accentColor
        }
        if destructive {
            if reduceTransparency {
                return Color.red.opacity(colorScheme == .dark ? 0.30 : 0.16)
            }
            if isHovered && !isDisabled {
                return Color.red.opacity(colorScheme == .dark ? 0.28 : 0.16)
            }
            return Color.red.opacity(colorScheme == .dark ? 0.18 : 0.10)
        }
        if reduceTransparency {
            return isHovered && !isDisabled
                ? Color(nsColor: .selectedControlColor).opacity(0.24)
                : Color(nsColor: .controlColor)
        }
        if isHovered && !isDisabled {
            return colorScheme == .dark
                ? Color(nsColor: .controlColor).opacity(0.88)
                : Color.primary.opacity(0.12)
        }
        return colorScheme == .dark
            ? Color(nsColor: .controlBackgroundColor).opacity(0.76)
            : Color.primary.opacity(0.068)
    }
}

/// Compact hover-circle icon button (`24×24pt` visual plate, `28×28pt` hit target per `gestures.md`).
public struct CompactHoverIconButton: View {
    let systemImage: String
    let helpText: String
    let accessibilityLabelText: String
    var symbolSize: CGFloat = 11.5
    var symbolWeight: Font.Weight = .medium
    var tint: Color? = nil
    var isDisabled: Bool = false
    let action: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.controlActiveState) private var controlActiveState

    public init(
        systemImage: String,
        helpText: String,
        accessibilityLabel: String? = nil,
        symbolSize: CGFloat = 11.5,
        symbolWeight: Font.Weight = .medium,
        tint: Color? = nil,
        isDisabled: Bool = false,
        action: @escaping () -> Void
    ) {
        self.systemImage = systemImage
        self.helpText = helpText
        self.accessibilityLabelText = accessibilityLabel ?? helpText
        self.symbolSize = symbolSize
        self.symbolWeight = symbolWeight
        self.tint = tint
        self.isDisabled = isDisabled
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: symbolSize, weight: symbolWeight))
                .foregroundStyle(resolvedForeground)
                .frame(width: 24, height: 24)
                .background(
                    isHovered && !isDisabled
                        ? (tint ?? Color.primary).opacity(colorScheme == .dark ? 0.18 : 0.10)
                        : Color.clear,
                    in: Circle()
                )
                .frame(width: 28, height: 28)
                .contentShape(Circle())
        }
        .buttonStyle(TactilePressButtonStyle())
        .disabled(isDisabled)
        .opacity(isDisabled ? 0.42 : 1.0)
        .onHover { hovering in
            isHovered = hovering
        }
        .onChange(of: controlActiveState) { _, state in
            if state != .key { isHovered = false }
        }
        .onDisappear { isHovered = false }
        .help(helpText)
        .accessibilityLabel(accessibilityLabelText)
    }

    private var resolvedForeground: Color {
        if let tint {
            return colorScheme == .dark ? tint.mix(with: .white, by: 0.20) : tint
        }
        return isHovered ? .primary : .secondary
    }
}
