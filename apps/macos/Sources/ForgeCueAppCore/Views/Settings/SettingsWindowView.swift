import ForgeCueFFI
import SwiftUI

/// Native macOS Settings window with `TabView` as the direct root view (`settings.md › Desktop (macOS)`).
///
/// All 5 panes share a uniform `640pt` width so tab icons stay anchored under the pointer while
/// only window height adapts cleanly per pane. Uses `.sheet(item:)` to prevent stale sheet state.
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
            item: Binding(
                get: { store.addAccountSheetRequest?.host == .settings ? store.addAccountSheetRequest : nil },
                set: { if $0 == nil { store.dismissAddAccountSheet() } }
            )
        ) { req in
            AddAccountSheet(
                store: store,
                initialForge: req.forge,
                initialHostname: req.hostname
            )
        }
        .modifier(HostScopedConfirmationModifier(store: store, host: .settings))
    }
}

private struct SettingsFeedbackModifier: ViewModifier {
    @Bindable var store: AppStore
    let language: AppLanguage

    func body(content: Content) -> some View {
        content
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if store.transientToast != nil || store.lastErrorMessage != nil {
                    VStack(spacing: 8) {
                        if let toast = store.transientToast {
                            TransientToastPill(
                                toast: toast,
                                language: language,
                                onGlassSurface: false,
                                onUndo: { id in store.undoPendingCommit(id: id) },
                                onDismiss: { store.dismissTransientStatus() }
                            )
                            .padding(.top, 6)
                        }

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
                    .padding(.bottom, store.lastErrorMessage == nil ? 12 : 0)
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
