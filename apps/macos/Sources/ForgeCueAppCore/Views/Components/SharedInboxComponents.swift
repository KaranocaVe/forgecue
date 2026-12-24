import ForgeCueFFI
import SwiftUI

/// Shared filter menu content used by both `MainInboxView` toolbar and `MenuBarInboxView` header.
public struct InboxFilterMenuContent: View {
    @Bindable var store: AppStore
    let language: AppLanguage

    public init(store: AppStore, language: AppLanguage) {
        self.store = store
        self.language = language
    }

    public var body: some View {
        let readOnly = store.snapshot.configStatus.readOnly

        Picker(
            L10n.t("menu.group_by", language: language),
            selection: Binding(
                get: { store.config.ui.groupBy },
                set: { val in store.updateConfig { $0.ui.groupBy = val } }
            )
        ) {
            Text(L10n.t("grouping.repository", language: language)).tag("REPOSITORY")
            Text(L10n.t("grouping.date", language: language)).tag("DATE")
        }
        .disabled(readOnly)

        Divider()

        Toggle(
            L10n.t("menu.participating_only", language: language),
            isOn: Binding(
                get: { store.config.settings.participating },
                set: { _ in store.toggleParticipating() }
            )
        )
        .disabled(readOnly)

        if store.snapshot.accounts.count > 1 {
            Section(L10n.t("filters.accounts", language: language)) {
                ForEach(store.snapshot.accounts, id: \.id) { acct in
                    Toggle(
                        "@\(acct.login) (\(PresentationMapping.displayHost(acct.hostname)))",
                        isOn: Binding(
                            get: { store.localAccountFilters.contains(acct.id) },
                            set: { _ in store.toggleLocalAccountFilter(acct.id) }
                        )
                    )
                }
            }
        }

        Divider()

        Button(L10n.t("menu.manage_filters", language: language)) {
            store.openSettings(pane: .filters)
        }

        if store.hasActiveFilters {
            Button(L10n.t("filters.clear_all", language: language)) {
                store.clearAllFilters()
            }
        }
    }
}

/// Shared contextual SSO + error banner stack rendered across Inbox and Settings surfaces.
public struct InboxBannerStack: View {
    @Bindable var store: AppStore
    let language: AppLanguage
    var includeSso: Bool = true

    public init(store: AppStore, language: AppLanguage, includeSso: Bool = true) {
        self.store = store
        self.language = language
        self.includeSso = includeSso
    }

    public var body: some View {
        VStack(spacing: 8) {
            if includeSso && store.needsSsoBanner {
                ContextualCapsuleBanner(
                    symbolName: "lock.shield.fill",
                    tint: .orange,
                    message: L10n.t("banner.sso_required", language: language),
                    actionTitle: L10n.t("settings.pane.accounts", language: language),
                    onAction: { store.openSettings(pane: .accounts) },
                    onDismiss: { store.dismissedSsoBanner = true },
                    dismissLabel: L10n.t("action.dismiss", language: language)
                )
            }

            if let err = store.lastErrorMessage {
                ContextualCapsuleBanner(
                    symbolName: "exclamationmark.triangle.fill",
                    tint: .red,
                    message: err,
                    onDismiss: { store.lastErrorMessage = nil },
                    dismissLabel: L10n.t("action.dismiss", language: language)
                )
            }
        }
    }
}

/// Shared empty / offline / error / loading state view for both Main Window and Menu Bar surfaces.
public struct InboxEmptyStateView: View {
    @Bindable var store: AppStore
    let language: AppLanguage
    let isFiltered: Bool
    let addAccountHost: AddAccountSheetHost

    public init(
        store: AppStore,
        language: AppLanguage,
        isFiltered: Bool,
        addAccountHost: AddAccountSheetHost
    ) {
        self.store = store
        self.language = language
        self.isFiltered = isFiltered
        self.addAccountHost = addAccountHost
    }

    public var body: some View {
        if store.snapshot.accounts.isEmpty {
            ContentUnavailableView {
                Label(L10n.t("empty.welcome.title", language: language), systemImage: "bell.badge")
            } description: {
                Text(L10n.t("empty.welcome.subtitle", language: language))
            } actions: {
                Button(L10n.t("accounts.add_button", language: language)) {
                    store.presentAddAccountSheet(forge: "github", host: addAccountHost)
                }
                .buttonStyle(.borderedProminent)
            }
        } else if store.snapshot.status == "offline" {
            ContentUnavailableView {
                Label(L10n.errorTitle("OFFLINE", language: language), systemImage: "wifi.slash")
            } description: {
                Text(L10n.errorDescription("OFFLINE", language: language))
            } actions: {
                Button(L10n.t("action.retry", language: language)) {
                    Task { await store.refreshNow(force: true) }
                }
            }
        } else if store.snapshot.status == "error", let globalErr = store.snapshot.globalError {
            ContentUnavailableView {
                Label(L10n.errorTitle(globalErr.kind, language: language), systemImage: "exclamationmark.triangle")
            } description: {
                Text(L10n.errorDescription(globalErr.kind, language: language))
            } actions: {
                if globalErr.kind == "BAD_CREDENTIALS" || globalErr.kind == "MISSING_SCOPES" {
                    Button(L10n.t("settings.pane.accounts", language: language)) {
                        store.openSettings(pane: .accounts)
                    }
                    .buttonStyle(.borderedProminent)
                } else {
                    Button(L10n.t("action.retry", language: language)) {
                        Task { await store.refreshNow(force: true) }
                    }
                }
            }
        } else if store.snapshot.status == "loading" || store.syncProgress.inProgress {
            VStack(spacing: 10) {
                ProgressView()
                Text(L10n.t("status.syncing", language: language))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if isFiltered {
            ContentUnavailableView {
                Label(L10n.t("empty.no_matches.title", language: language), systemImage: "magnifyingglass")
            } description: {
                Text(L10n.t("empty.no_matches.subtitle", language: language))
            } actions: {
                Button(L10n.t("filters.clear_all", language: language)) {
                    store.clearAllFilters()
                }
            }
        } else {
            ContentUnavailableView {
                Label(L10n.t("empty.all_read.title", language: language), systemImage: "checkmark.circle")
            } description: {
                Text(L10n.t("empty.all_read.subtitle", language: language))
            }
        }
    }
}

/// Shared bottom transient confirmation strip (e.g., "Link copied", "Configuration reloaded").
public struct TransientStatusStrip: View {
    let message: String

    public init(message: String) {
        self.message = message
    }

    public var body: some View {
        VStack(spacing: 0) {
            Divider()
                .opacity(0.6)
            HStack(spacing: 6) {
                Image(systemName: "checkmark.circle.fill")
                    .foregroundStyle(.green)
                Text(message)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                Spacer()
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
        }
    }
}
