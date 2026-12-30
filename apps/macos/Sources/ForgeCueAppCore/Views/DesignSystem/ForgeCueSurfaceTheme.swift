import AppKit
import ForgeCueFFI
import SwiftUI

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
                    shape.strokeBorder(Color.white.opacity(0.06), lineWidth: 0.5)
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

/// Genuine SwiftUI `Layout` that wraps heterogeneous pill chips cleanly across rows,
/// supports `.leading` / `.center` / `.trailing` horizontal row alignment, and clamps
/// unusually wide chips to the available container width.
public struct FlowLayout: Layout {
    public var spacing: CGFloat
    public var lineSpacing: CGFloat
    public var alignment: HorizontalAlignment

    public init(spacing: CGFloat = 6, lineSpacing: CGFloat = 6, alignment: HorizontalAlignment = .leading) {
        self.spacing = spacing
        self.lineSpacing = lineSpacing
        self.alignment = alignment
    }

    private struct Row {
        var items: [(subview: LayoutSubview, size: CGSize)] = []
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func computeRows(maxWidth: CGFloat, subviews: Subviews) -> [Row] {
        let childProposal = ProposedViewSize(width: maxWidth.isFinite ? maxWidth : nil, height: nil)
        var rows: [Row] = []
        var current = Row()

        for subview in subviews {
            let natural = subview.sizeThatFits(childProposal)
            let clampedW = min(natural.width, maxWidth)
            let itemSize = CGSize(width: clampedW, height: natural.height)
            let neededWidth = current.items.isEmpty ? clampedW : current.width + spacing + clampedW
            if !current.items.isEmpty && neededWidth > maxWidth {
                rows.append(current)
                current = Row(items: [(subview, itemSize)], width: clampedW, height: natural.height)
            } else {
                current.items.append((subview, itemSize))
                current.width = neededWidth
                current.height = max(current.height, natural.height)
            }
        }
        if !current.items.isEmpty {
            rows.append(current)
        }
        return rows
    }

    public func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let maxWidth = proposal.width ?? .infinity
        let rows = computeRows(maxWidth: maxWidth, subviews: subviews)
        let widestRow = rows.map(\.width).max() ?? 0
        let totalHeight = rows.enumerated().reduce(CGFloat(0)) { acc, pair in
            acc + pair.element.height + (pair.offset > 0 ? lineSpacing : 0)
        }
        return CGSize(width: min(maxWidth, widestRow), height: totalHeight)
    }

    public func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let rows = computeRows(maxWidth: bounds.width, subviews: subviews)
        var currentY = bounds.minY

        for row in rows {
            let startX: CGFloat = switch alignment {
            case .center:
                bounds.minX + max(0, (bounds.width - row.width) / 2)
            case .trailing:
                bounds.maxX - row.width
            default:
                bounds.minX
            }
            var currentX = startX
            for item in row.items {
                let yOffset = (row.height - item.size.height) / 2
                item.subview.place(
                    at: CGPoint(x: currentX, y: currentY + yOffset),
                    proposal: ProposedViewSize(width: item.size.width, height: item.size.height)
                )
                currentX += item.size.width + spacing
            }
            currentY += row.height + lineSpacing
        }
    }
}
