import AppKit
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

/// Crisp, zero-bounce press state for custom macOS controls (`buttons.md › Best practices`).
public struct TactilePressButtonStyle: ButtonStyle {
    public init() {}

    public func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .opacity(configuration.isPressed ? 0.68 : 1.0)
    }
}
