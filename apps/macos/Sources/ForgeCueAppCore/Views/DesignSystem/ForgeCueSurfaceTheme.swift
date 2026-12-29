import AppKit
import ForgeCueFFI
import SwiftUI

// MARK: - macOS 26/27 Liquid Glass & Scroll Edge Primitives

public extension View {
    /// Applies Apple's native macOS 26/27 scroll edge effect strictly where content scrolls
    /// beneath floating chrome (`scroll-views.md › Scroll edge effects`).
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

    /// Preserves native macOS 26/27 top scroll-edge separation under the Settings `TabView` toolbar
    /// without adding decorative bottom fades where no floating bottom bar exists.
    @ViewBuilder
    func forgeCueSettingsScrollChrome() -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self
                .scrollEdgeEffectStyle(.hard, for: .top)
                .scrollEdgeEffectHidden(true, for: .bottom)
        } else {
            self
        }
        #else
        self
        #endif
    }

    /// Suppresses per-pane top/bottom scroll-edge hairlines inside horizontal master-detail Settings
    /// layouts (such as Accounts) so the full-width top divider spans both columns uniformly without
    /// a dangling half-width toolbar seam.
    @ViewBuilder
    func forgeCueSplitInnerScrollChrome() -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self
                .scrollEdgeEffectHidden(true, for: .all)
                .clipped()
        } else {
            self
        }
        #else
        self
        #endif
    }

    /// Applies genuine macOS 26+ Liquid Glass `.regular` capsule material strictly to
    /// standalone floating functional overlays over content surfaces (never nested on glass),
    /// with opaque/high-contrast fallbacks for Reduce Transparency, Increase Contrast, and macOS 15.
    @ViewBuilder
    func forgeCueGlassCapsule(
        interactive: Bool = false,
        onGlassSurface: Bool = false,
        reduceTransparency: Bool = false,
        increasedContrast: Bool = false,
        colorScheme: ColorScheme = .light
    ) -> some View {
        if reduceTransparency || onGlassSurface {
            self
                .background(
                    reduceTransparency
                        ? AnyShapeStyle(Color(nsColor: .controlBackgroundColor))
                        : AnyShapeStyle(.regularMaterial),
                    in: Capsule()
                )
                .overlay(
                    Capsule()
                        .strokeBorder(
                            Color.primary.opacity(increasedContrast ? 0.48 : (colorScheme == .dark ? 0.16 : 0.12)),
                            lineWidth: increasedContrast ? 1 : 0.5
                        )
                )
        } else {
            #if compiler(>=6.2)
            if #available(macOS 26.0, *) {
                self
                    .glassEffect(interactive ? .regular.interactive() : .regular, in: .capsule)
                    .overlay {
                        if increasedContrast {
                            Capsule().strokeBorder(Color.primary.opacity(0.45), lineWidth: 1)
                        }
                    }
            } else {
                self
                    .background(.regularMaterial, in: Capsule())
                    .overlay(
                        Capsule()
                            .strokeBorder(
                                Color.primary.opacity(increasedContrast ? 0.45 : (colorScheme == .dark ? 0.14 : 0.10)),
                                lineWidth: increasedContrast ? 1 : 0.5
                            )
                    )
            }
            #else
            self
                .background(.regularMaterial, in: Capsule())
                .overlay(
                    Capsule()
                        .strokeBorder(
                            Color.primary.opacity(increasedContrast ? 0.45 : (colorScheme == .dark ? 0.14 : 0.10)),
                            lineWidth: increasedContrast ? 1 : 0.5
                        )
                )
            #endif
        }
    }
}

// MARK: - Consistent Sync Progress Indicator (`progress-indicators.md`)

/// Determinate when syncing multiple accounts (`completedAccounts / totalAccounts`),
/// circular indeterminate for single-account syncs; never carries redundant text labels.
public struct ForgeCueSyncProgressIndicator: View {
    let progress: FfiSyncProgress
    let language: AppLanguage

    public init(progress: FfiSyncProgress, language: AppLanguage) {
        self.progress = progress
        self.language = language
    }

    public var body: some View {
        Group {
            if progress.totalAccounts > 1 {
                ProgressView(
                    value: Double(min(progress.completedAccounts, progress.totalAccounts)),
                    total: Double(progress.totalAccounts)
                )
                .progressViewStyle(.circular)
                .controlSize(.small)
                .accessibilityLabel(L10n.t("status.syncing", language: language))
                .accessibilityValue("\(progress.completedAccounts) / \(progress.totalAccounts)")
            } else {
                ProgressView()
                    .controlSize(.small)
                    .accessibilityLabel(L10n.t("status.syncing", language: language))
            }
        }
    }
}

// MARK: - Native Menu Bar Popover Shell & Borderless Soft Apple Modules

/// Preserves macOS 26/27 `MenuBarExtra(.window)`'s native Liquid Glass popover surface while
/// honoring Reduce Transparency and Increase Contrast live (`liquid-glass.md`, `dark-mode.md`).
public struct MenuBarShellBackground: View {
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init() {}

    public var body: some View {
        if reduceTransparency {
            Color(nsColor: .windowBackgroundColor)
        } else {
            #if compiler(>=6.2)
            if #available(macOS 26.0, *) {
                let washOpacity: Double = (contrast == .increased) ? 0.42 : 0.22
                (colorScheme == .dark ? Color.black : Color.white).opacity(washOpacity)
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
/// and Control Center, using semantic AppKit surfaces and adapting cleanly to Reduce Transparency
/// and Increase Contrast (`dark-mode.md`, `liquid-glass.md`).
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
                    shape.strokeBorder(Color.primary.opacity(0.42), lineWidth: 1)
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
            ? Color(nsColor: .controlBackgroundColor).opacity(0.78)
            : Color(nsColor: .controlBackgroundColor).opacity(0.66)
    }
}

/// Borderless soft grouped surface modeled on macOS 26/27 Apple Passwords and System Settings.
public struct AppleDetailGroupSurface<Content: View>: View {
    private let cornerRadius: CGFloat
    private let content: Content

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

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
                    shape.strokeBorder(Color.primary.opacity(0.38), lineWidth: 1)
                } else if colorScheme == .dark {
                    shape.strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5)
                }
            }
    }

    private var surfaceFill: Color {
        if reduceTransparency {
            return Color(nsColor: .controlBackgroundColor)
        }
        return colorScheme == .light
            ? Color.primary.opacity(0.036)
            : Color.white.opacity(0.055)
    }
}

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
                            .foregroundStyle(isSelected ? Color.accentColor : Color.secondary)
                            .accessibilityHidden(true)

                        Text(title(option))
                            .font(.callout.weight(isSelected ? .semibold : .medium))
                            .lineLimit(1)

                        if itemCount > 0 {
                            Text("\(itemCount)")
                                .font(.caption.weight(.semibold).monospacedDigit())
                                .foregroundStyle(
                                    isSelected
                                        ? Color.accentColor
                                        : Color.secondary
                                )
                        }
                    }
                    .foregroundStyle(isSelected ? Color.primary : (isHovered ? Color.primary : Color.primary.opacity(0.78)))
                    .frame(maxWidth: .infinity, minHeight: 26)
                    .padding(.horizontal, 8)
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

                    Text("\(count)")
                        .font(.headline.weight(.bold).monospacedDigit())
                        .foregroundStyle(countColor)
                        .lineLimit(1)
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
        return count > 0 ? .primary : Color.primary.opacity(colorScheme == .dark ? 0.44 : 0.36)
    }

    /// Deterministic WCAG >= 4.7:1 white-foreground tile colors matching Apple system hues
    /// without subscribing the sidebar to `@Environment(\.self)`.
    static func accessibleTileColor(for tint: Color, colorScheme: ColorScheme) -> Color {
        let baseRgb: (Double, Double, Double) = switch tint {
        case .blue: (0.0, 112.0 / 255.0, 240.0 / 255.0)
        case .cyan: (0.0, 146.0 / 255.0, 206.0 / 255.0)
        case .orange: (224.0 / 255.0, 112.0 / 255.0, 0.0)
        case .indigo: (88.0 / 255.0, 86.0 / 255.0, 214.0 / 255.0)
        case .red: (218.0 / 255.0, 44.0 / 255.0, 38.0 / 255.0)
        case .teal: (0.0, 134.0 / 255.0, 152.0 / 255.0)
        case .green: (26.0 / 255.0, 146.0 / 255.0, 62.0 / 255.0)
        case .purple: (146.0 / 255.0, 64.0 / 255.0, 204.0 / 255.0)
        default: (0.0, 112.0 / 255.0, 240.0 / 255.0)
        }
        let adjusted = PresentationMapping.accessibleWhiteTextRgb(
            red: baseRgb.0,
            green: baseRgb.1,
            blue: baseRgb.2,
            targetContrast: 4.7
        )
        return Color(.sRGB, red: adjusted.red, green: adjusted.green, blue: adjusted.blue, opacity: 1.0)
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

// MARK: - Apple Control Center / Reminders Solid Circular Subject Badge

/// Authentic Apple first-party circular icon badge with WCAG-calibrated fill so white glyphs
/// remain readable across green, orange, cyan, and accent-colored focused selections.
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
                                calibrated.mix(with: .white, by: colorScheme == .dark ? 0.10 : 0.12),
                                calibrated,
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
                    .font(.system(size: max(10, size * 0.44), weight: .semibold))
                    .foregroundStyle(.white)
            } else if PresentationMapping.isIpOrHostAddress(seed) {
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
                        .font(.title3.weight(.semibold))
                        .foregroundStyle(tint)
                        .frame(width: 22, height: 22)
                        .accessibilityHidden(true)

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
