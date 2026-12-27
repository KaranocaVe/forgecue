import ForgeCueFFI
import SwiftUI

/// Native macOS Settings window with `TabView` as the direct root view (`settings.md › Desktop (macOS)`).
///
/// Using SwiftUI's modern `Tab` API directly at root lets AppKit's `NSTabViewController`
/// manage the Liquid Glass top tab bar, pane-synced window titles, and smooth height
/// transitions without ever clipping bottom cards.
public struct SettingsWindowView: View {
    @Bindable var store: AppStore

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        TabView(selection: $store.selectedSettingsPane) {
            Tab(
                SettingsPane.general.title(language: lang),
                systemImage: SettingsPane.general.symbolName,
                value: SettingsPane.general
            ) {
                GeneralSettingsPane(store: store)
                    .modifier(SettingsFeedbackModifier(store: store, language: lang))
            }

            Tab(
                SettingsPane.notifications.title(language: lang),
                systemImage: SettingsPane.notifications.symbolName,
                value: SettingsPane.notifications
            ) {
                NotificationsSettingsPane(store: store)
                    .modifier(SettingsFeedbackModifier(store: store, language: lang))
            }

            Tab(
                SettingsPane.filters.title(language: lang),
                systemImage: SettingsPane.filters.symbolName,
                value: SettingsPane.filters
            ) {
                FiltersSettingsPane(store: store)
                    .modifier(SettingsFeedbackModifier(store: store, language: lang))
            }

            Tab(
                SettingsPane.accounts.title(language: lang),
                systemImage: SettingsPane.accounts.symbolName,
                value: SettingsPane.accounts
            ) {
                AccountsSettingsView(store: store)
                    .modifier(SettingsFeedbackModifier(store: store, language: lang))
            }

            Tab(
                SettingsPane.advanced.title(language: lang),
                systemImage: SettingsPane.advanced.symbolName,
                value: SettingsPane.advanced
            ) {
                AdvancedSettingsPane(store: store)
                    .modifier(SettingsFeedbackModifier(store: store, language: lang))
            }
        }
        .sheet(
            isPresented: Binding(
                get: { store.presentingAddAccountForge != nil && store.addAccountSheetHost == .settings },
                set: { if !$0 { store.dismissAddAccountSheet() } }
            )
        ) {
            AddAccountSheet(
                store: store,
                initialForge: store.presentingAddAccountForge ?? "github",
                initialHostname: store.presentingAddAccountHostname
            )
        }
    }
}

private struct SettingsFeedbackModifier: ViewModifier {
    @Bindable var store: AppStore
    let language: AppLanguage

    func body(content: Content) -> some View {
        content
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if store.lastErrorMessage != nil {
                    VStack(spacing: 0) {
                        Divider()
                        InboxBannerStack(
                            store: store,
                            language: language,
                            includeSso: false,
                            compact: true
                        )
                        .padding(.horizontal, 16)
                        .padding(.vertical, 10)
                    }
                    .background(.bar)
                }
            }
            .overlay(alignment: .bottom) {
                if let message = store.transientStatusMessage {
                    TransientToastPill(message: message)
                        .padding(.bottom, store.lastErrorMessage != nil ? 66 : 14)
                        .transition(.opacity)
                }
            }
    }
}

struct ReadOnlyConfigNotice: View {
    let newerSchema: Bool
    let language: AppLanguage

    var body: some View {
        Section {
            Label(
                L10n.t(newerSchema ? "settings.readonly.newer" : "settings.readonly.generic", language: language),
                systemImage: "lock.fill"
            )
            .foregroundStyle(.orange)
        }
    }
}
