import ForgeCueFFI
import SwiftUI

/// Main popover window shell: native left icon rail + active route view + toast banner.
public struct RootShellView: View {
    @Bindable var model: AppModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(model: AppModel) {
        self.model = model
    }

    public var body: some View {
        let lang = model.effectiveLanguage
        let loggedIn = !model.snapshot.accounts.isEmpty

        HStack(spacing: 0) {
            // Left Sidebar Rail
            ForgeCueGlassGroup(spacing: 6) {
                VStack(spacing: 8) {
                    railButton(
                        symbol: "bell.badge",
                        active: model.route == .inbox,
                        badge: model.snapshot.unreadCount > 0 ? "\(model.snapshot.unreadCount)" : nil,
                        help: L10n.t("nav.inbox", language: lang)
                    ) {
                        model.route = .inbox
                    }

                    if loggedIn {
                        railButton(
                            symbol: model.config.settings.participating ? "scope" : "eye",
                            active: model.config.settings.participating,
                            help: L10n.t("nav.focused_mode", language: lang)
                        ) {
                            model.toggleParticipating()
                        }

                        railButton(
                            symbol: "line.3.horizontal.decrease.circle",
                            active: model.route == .filters || model.hasActiveFilters,
                            help: L10n.t("nav.filters", language: lang)
                        ) {
                            model.route = (model.route == .filters) ? .inbox : .filters
                        }

                        railButton(
                            symbol: "smallcircle.filled.circle",
                            active: false,
                            help: L10n.t("nav.my_issues", language: lang)
                        ) {
                            model.openAccountShortcut("issues")
                        }

                        railButton(
                            symbol: "arrow.triangle.pull",
                            active: false,
                            help: L10n.t("nav.my_prs", language: lang)
                        ) {
                            model.openAccountShortcut("pulls")
                        }
                    }

                    Spacer()

                    if loggedIn {
                        railButton(
                            symbol: "arrow.clockwise",
                            active: model.syncProgress.inProgress,
                            help: L10n.t("nav.refresh", language: lang)
                        ) {
                            Task { await model.refreshNow(force: true) }
                        }

                        railButton(
                            symbol: "person.2",
                            active: model.route == .accounts,
                            help: L10n.t("nav.accounts", language: lang)
                        ) {
                            model.route = .accounts
                        }

                        railButton(
                            symbol: "gearshape",
                            active: model.route == .settings,
                            help: L10n.t("nav.settings", language: lang)
                        ) {
                            model.route = (model.route == .settings) ? .inbox : .settings
                        }
                    } else {
                        railButton(
                            symbol: "power",
                            active: false,
                            help: L10n.t("nav.quit", language: lang)
                        ) {
                            NSApp.terminate(nil)
                        }
                    }
                }
                .padding(.vertical, 10)
                .padding(.horizontal, 6)
            }
            .frame(width: 48)
            .background(.ultraThinMaterial)

            Divider()

            // Active Route Content
            ZStack(alignment: .bottom) {
                Group {
                    switch model.route {
                    case .inbox:
                        InboxView(model: model)
                    case .filters:
                        FiltersView(model: model)
                    case .accounts:
                        AccountsView(model: model)
                    case .accountScopes(let aid):
                        AccountScopesView(model: model, accountId: aid)
                    case .settings:
                        SettingsView(model: model)
                    case .login(let forge):
                        LoginView(model: model, initialForge: forge)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)

                if let toast = model.toastMessage {
                    Text(toast)
                        .font(.caption.weight(.medium))
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .forgeCueSurface(useGlass: model.useGlassDesign, cornerRadius: 16)
                        .padding(.bottom, 12)
                        .transition(reduceMotion ? .opacity : .move(edge: .bottom).combined(with: .opacity))
                }
            }
        }
        .frame(
            width: 520 * CGFloat(max(50, min(120, model.config.ui.zoomPercentage))) / 100.0,
            height: 480 * CGFloat(max(50, min(120, model.config.ui.zoomPercentage))) / 100.0
        )
        .preferredColorScheme(model.preferredColorScheme)
    }

    private func railButton(
        symbol: String,
        active: Bool,
        badge: String? = nil,
        help: String,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            ZStack(alignment: .topTrailing) {
                Image(systemName: symbol)
                    .font(.system(size: 15, weight: active ? .semibold : .regular))
                    .foregroundStyle(active ? Color.accentColor : Color.secondary)
                    .frame(width: 32, height: 30)
                    .background(
                        active ? Color.accentColor.opacity(0.14) : Color.clear,
                        in: RoundedRectangle(cornerRadius: 7, style: .continuous)
                    )
                if let badge {
                    Text(badge)
                        .font(.system(size: 8.5, weight: .bold).monospacedDigit())
                        .foregroundStyle(.white)
                        .padding(.horizontal, 3.5)
                        .padding(.vertical, 1)
                        .background(Color.accentColor, in: Capsule())
                        .offset(x: 4, y: -3)
                }
            }
        }
        .buttonStyle(.plain)
        .help(help)
        .accessibilityLabel(help)
    }
}
