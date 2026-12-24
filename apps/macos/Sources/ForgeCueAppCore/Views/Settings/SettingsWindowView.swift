import ForgeCueFFI
import SwiftUI

/// Pure SwiftUI macOS Settings Window (`Settings` scene with `TabView`).
///
/// Surfaces errors and transient confirmation strips across all panes so configuration
/// reloads, Gitify imports, and validation feedback are always visible.
public struct SettingsWindowView: View {
    @Bindable var store: AppStore

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        VStack(spacing: 0) {
            if store.lastErrorMessage != nil {
                InboxBannerStack(store: store, language: lang, includeSso: false)
                    .padding(.horizontal, 16)
                    .padding(.top, 10)
            }

            TabView(selection: $store.selectedSettingsPane) {
                GeneralSettingsPane(store: store)
                    .tabItem {
                        Label(SettingsPane.general.title(language: lang), systemImage: SettingsPane.general.symbolName)
                    }
                    .tag(SettingsPane.general)

                NotificationsSettingsPane(store: store)
                    .tabItem {
                        Label(SettingsPane.notifications.title(language: lang), systemImage: SettingsPane.notifications.symbolName)
                    }
                    .tag(SettingsPane.notifications)

                FiltersSettingsPane(store: store)
                    .tabItem {
                        Label(SettingsPane.filters.title(language: lang), systemImage: SettingsPane.filters.symbolName)
                    }
                    .tag(SettingsPane.filters)

                AccountsSettingsView(store: store)
                    .tabItem {
                        Label(SettingsPane.accounts.title(language: lang), systemImage: SettingsPane.accounts.symbolName)
                    }
                    .tag(SettingsPane.accounts)

                AdvancedSettingsPane(store: store)
                    .tabItem {
                        Label(SettingsPane.advanced.title(language: lang), systemImage: SettingsPane.advanced.symbolName)
                    }
                    .tag(SettingsPane.advanced)
            }

            if let message = store.transientStatusMessage {
                TransientStatusStrip(message: message)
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
                initialForge: store.presentingAddAccountForge ?? "github"
            )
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
