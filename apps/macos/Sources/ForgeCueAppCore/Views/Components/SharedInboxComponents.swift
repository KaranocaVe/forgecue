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
            Text(L10n.t("grouping.account", language: language)).tag("ACCOUNT")
            Text(L10n.t("grouping.source_category", language: language)).tag("SOURCE_CATEGORY")
            Text(L10n.t("grouping.urgency", language: language)).tag("URGENCY")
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
        .disabled(readOnly || store.snapshot.accounts.isEmpty)

        Toggle(
            L10n.t("filters.hide_bots", language: language),
            isOn: Binding(
                get: { store.config.filters.hideBots },
                set: { val in store.updateConfig { $0.filters.hideBots = val } }
            )
        )
        .disabled(readOnly)

        if store.snapshot.accounts.count > 1 {
            Section(L10n.t("filters.accounts", language: language)) {
                ForEach(store.snapshot.accounts, id: \.id) { acct in
                    Toggle(
                        "\(PresentationMapping.displayAccountHandle(acct)) (\(PresentationMapping.displayHost(acct.hostname, forge: acct.forge)))",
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
    var compact: Bool = false
    var floating: Bool = false

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(
        store: AppStore,
        language: AppLanguage,
        includeSso: Bool = true,
        compact: Bool = false,
        floating: Bool = false
    ) {
        self.store = store
        self.language = language
        self.includeSso = includeSso
        self.compact = compact
        self.floating = floating
    }

    public var body: some View {
        VStack(spacing: 6) {
            if includeSso && store.needsSsoBanner {
                compactBannerRow(
                    symbol: "lock.shield.fill",
                    tint: .orange,
                    message: L10n.t("banner.sso_required", language: language),
                    actionTitle: L10n.t("settings.pane.accounts", language: language),
                    onAction: { store.openSettings(pane: .accounts) },
                    onDismiss: { store.dismissedSsoBanner = true }
                )
            }

            if let err = store.lastErrorMessage {
                compactBannerRow(
                    symbol: "exclamationmark.triangle.fill",
                    tint: .red,
                    message: err,
                    actionTitle: nil,
                    onAction: nil,
                    onDismiss: { store.lastErrorMessage = nil }
                )
            }
        }
    }

    private func compactBannerRow(
        symbol: String,
        tint: Color,
        message: String,
        actionTitle: String?,
        onAction: (() -> Void)?,
        onDismiss: @escaping () -> Void
    ) -> some View {
        let increased = (contrast == .increased)
        let shape = RoundedRectangle(cornerRadius: 10, style: .continuous)

        return HStack(spacing: 8) {
            Image(systemName: symbol)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(
                    colorScheme == .light
                        ? tint.mix(with: .black, by: 0.12)
                        : tint.mix(with: .white, by: 0.14)
                )

            Text(message)
                .font(compact ? .callout : .callout.weight(.medium))
                .foregroundStyle(.primary)
                .lineLimit(2)

            Spacer(minLength: 4)

            if let actionTitle, let onAction {
                Button(actionTitle, action: onAction)
                    .controlSize(.small)
            }

            Button(action: onDismiss) {
                Image(systemName: "xmark")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: 24, height: 24)
                    .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(L10n.t("action.dismiss", language: language))
        }
        .padding(.leading, 12)
        .padding(.trailing, 8)
        .padding(.vertical, 7)
        .background {
            if reduceTransparency {
                shape.fill(Color(nsColor: .controlBackgroundColor))
            } else {
                shape.fill(.regularMaterial)
            }
            shape.fill(tint.opacity(colorScheme == .dark ? 0.20 : 0.12))
        }
        .overlay(
            shape.strokeBorder(
                tint.opacity(increased ? 0.65 : (colorScheme == .dark ? 0.38 : 0.30)),
                lineWidth: increased ? 1 : 0.5
            )
        )
        .shadow(
            color: floating ? Color.black.opacity(colorScheme == .dark ? 0.32 : 0.12) : .clear,
            radius: floating ? 8 : 0,
            y: floating ? 2 : 0
        )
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

/// Shared floating transient toast pill (e.g., "Link copied", "Configuration reloaded").
public struct TransientToastPill: View {
    let message: String

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(message: String) {
        self.message = message
    }

    public var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundStyle(.green)
            Text(message)
                .font(.callout.weight(.medium))
                .foregroundStyle(.primary)
                .lineLimit(1)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .forgeCueGlassCapsule(
            interactive: false,
            reduceTransparency: reduceTransparency,
            increasedContrast: contrast == .increased,
            colorScheme: colorScheme
        )
    }
}
