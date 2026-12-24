import SwiftUI

/// Native surface modifier embracing macOS 26+ Liquid Glass (`glassEffect` / `GlassEffectContainer`)
/// with strict availability checks and automatic accessibility degradation for macOS 15+.
public struct ForgeCueGlassSurface: ViewModifier {
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.colorSchemeContrast) private var colorSchemeContrast

    let useGlass: Bool
    let cornerRadius: CGFloat
    let interactive: Bool

    public init(useGlass: Bool, cornerRadius: CGFloat = 12, interactive: Bool = false) {
        self.useGlass = useGlass
        self.cornerRadius = cornerRadius
        self.interactive = interactive
    }

    private var shouldUseTranslucentGlass: Bool {
        useGlass && !reduceTransparency && colorSchemeContrast != .increased
    }

    public func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        if shouldUseTranslucentGlass {
            #if compiler(>=6.2)
            if #available(macOS 26.0, *) {
                content
                    .glassEffect(interactive ? .regular.interactive() : .regular, in: shape)
            } else {
                content
                    .background(.ultraThinMaterial, in: shape)
                    .overlay(shape.strokeBorder(.quaternary, lineWidth: 0.5))
            }
            #else
            content
                .background(.ultraThinMaterial, in: shape)
                .overlay(shape.strokeBorder(.quaternary, lineWidth: 0.5))
            #endif
        } else {
            content
                .background(Color(nsColor: .controlBackgroundColor), in: shape)
                .overlay(
                    shape.strokeBorder(
                        colorSchemeContrast == .increased
                            ? Color(nsColor: .separatorColor)
                            : Color(nsColor: .separatorColor).opacity(0.6),
                        lineWidth: colorSchemeContrast == .increased ? 1.5 : 0.75
                    )
                )
        }
    }
}

/// Groups sibling Liquid Glass surfaces into a `GlassEffectContainer` on macOS 26+.
public struct ForgeCueGlassGroup<Content: View>: View {
    let spacing: CGFloat
    @ViewBuilder let content: () -> Content

    public init(spacing: CGFloat = 8, @ViewBuilder content: @escaping () -> Content) {
        self.spacing = spacing
        self.content = content
    }

    public var body: some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            GlassEffectContainer(spacing: spacing) {
                content()
            }
        } else {
            content()
        }
        #else
        content()
        #endif
    }
}

public extension View {
    func forgeCueSurface(useGlass: Bool, cornerRadius: CGFloat = 12, interactive: Bool = false) -> some View {
        modifier(ForgeCueGlassSurface(useGlass: useGlass, cornerRadius: cornerRadius, interactive: interactive))
    }
}
