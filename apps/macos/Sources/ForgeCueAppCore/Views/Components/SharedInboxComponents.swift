import ForgeCueFFI
import SwiftUI

/// Shared filter menu content used by both `MainInboxView` toolbar and `MenuBarInboxView` header.
public struct InboxFilterMenuContent: View {
    @Bindable var store: AppStore
    let language: AppLanguage
    let host: PresentationHost
    @Environment(\.undoManager) private var undoManager

    public init(store: AppStore, language: AppLanguage, host: PresentationHost = .mainWindow) {
        self.store = store
        self.language = language
        self.host = host
    }

    public var body: some View {
        let readOnly = store.snapshot.configStatus.readOnly

        Picker(
            L10n.t("menu.group_by", language: language),
            selection: Binding(
                get: { store.config.ui.groupBy },
                set: { val in
                    store.updateConfig(
                        undoManager: undoManager,
                        actionName: L10n.t("menu.group_by", language: language)
                    ) { $0.ui.groupBy = val }
                }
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
                set: { _ in store.toggleParticipating(undoManager: undoManager) }
            )
        )
        .disabled(readOnly || store.snapshot.accounts.isEmpty)

        Toggle(
            L10n.t("filters.hide_bots", language: language),
            isOn: Binding(
                get: { store.config.filters.hideBots },
                set: { val in
                    store.updateConfig(
                        undoManager: undoManager,
                        actionName: L10n.t("filters.hide_bots", language: language)
                    ) { $0.filters.hideBots = val }
                }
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
                            set: { _ in store.toggleLocalAccountFilter(acct.id, undoManager: undoManager) }
                        )
                    )
                }
            }
        }

        Divider()

        Button(L10n.t("menu.manage_filters", language: language)) {
            store.openSettings(pane: .filters)
        }

        if store.activeFilterCount > 0 {
            Button(L10n.t("filters.clear_all_ellipsis", language: language)) {
                store.requestClearAllFilters(host: host, undoManager: undoManager)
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
                    actionTitle: L10n.t("action.open_account_settings", language: language),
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
                .font(.callout.weight(.semibold))
                .foregroundStyle(
                    colorScheme == .light
                        ? tint.mix(with: .black, by: 0.14)
                        : tint.mix(with: .white, by: 0.16)
                )
                .accessibilityHidden(true)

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
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: 24, height: 24)
                    .contentShape(Circle())
            }
            .buttonStyle(TactilePressButtonStyle())
            .help(L10n.t("tooltip.dismiss_banner", language: language))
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
///
/// Key HIG guarantees:
/// - Background polls NEVER wipe out empty/filtered views with a full-pane spinner (`loading.md`).
/// - Search empty states offer `"Clear Search"` (preserving `config.json` filter rules) and only
///   offer `"Clear Active Filters…"` as a secondary action when persistent filters are active.
/// - Destination views (`Alerts`, `Tasks`, `Reviews`, etc.) show accurate destination empty copy
///   rather than misleading `"All Caught Up"`.
public struct InboxEmptyStateView: View {
    @Bindable var store: AppStore
    let language: AppLanguage
    let searchQuery: String
    let isFiltered: Bool
    let addAccountHost: AddAccountSheetHost
    let confirmationHost: PresentationHost
    let emptyDestinationTitle: String?
    let onClearSearch: (() -> Void)?

    @Environment(\.undoManager) private var undoManager

    public init(
        store: AppStore,
        language: AppLanguage,
        searchQuery: String = "",
        isFiltered: Bool,
        addAccountHost: AddAccountSheetHost,
        confirmationHost: PresentationHost = .mainWindow,
        emptyDestinationTitle: String? = nil,
        onClearSearch: (() -> Void)? = nil
    ) {
        self.store = store
        self.language = language
        self.searchQuery = searchQuery
        self.isFiltered = isFiltered
        self.addAccountHost = addAccountHost
        self.confirmationHost = confirmationHost
        self.emptyDestinationTitle = emptyDestinationTitle
        self.onClearSearch = onClearSearch
    }

    public var body: some View {
        let trimmedSearch = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines)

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
                    Button(L10n.t("action.open_account_settings", language: language)) {
                        store.openSettings(pane: .accounts)
                    }
                    .buttonStyle(.borderedProminent)
                } else {
                    Button(L10n.t("action.retry", language: language)) {
                        Task { await store.refreshNow(force: true) }
                    }
                }
            }
        } else if store.snapshot.status == "loading" && !isFiltered && trimmedSearch.isEmpty {
            // Unlabeled spinning progress indicator strictly during cold initial load (`progress-indicators.md`).
            ProgressView()
                .accessibilityLabel(L10n.t("status.syncing", language: language))
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if !trimmedSearch.isEmpty {
            ContentUnavailableView {
                Label(
                    L10n.f("empty.no_search_results.title", language: language, trimmedSearch),
                    systemImage: "magnifyingglass"
                )
            } description: {
                Text(L10n.t("empty.no_search_results.subtitle", language: language))
            } actions: {
                HStack(spacing: 8) {
                    if let onClearSearch {
                        Button(L10n.t("action.clear_search", language: language), action: onClearSearch)
                            .buttonStyle(.borderedProminent)
                    }
                    if store.activeFilterCount > 0 {
                        Button(L10n.t("filters.clear_all_ellipsis", language: language)) {
                            store.requestClearAllFilters(host: confirmationHost, undoManager: undoManager)
                        }
                    }
                }
            }
        } else if isFiltered {
            ContentUnavailableView {
                Label(L10n.t("empty.no_matches.title", language: language), systemImage: "line.3.horizontal.decrease.circle")
            } description: {
                Text(L10n.t("empty.no_matches.subtitle", language: language))
            } actions: {
                Button(L10n.t("filters.clear_all_ellipsis", language: language)) {
                    store.requestClearAllFilters(host: confirmationHost, undoManager: undoManager)
                }
            }
        } else if let destinationTitle = emptyDestinationTitle {
            ContentUnavailableView {
                Label(
                    L10n.f("empty.destination.title", language: language, destinationTitle),
                    systemImage: "checkmark.circle"
                )
            } description: {
                Text(L10n.t("empty.destination.subtitle", language: language))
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

/// Shared floating transient status pill supporting interactive Undo (`undo-and-redo.md`),
/// explicit dismiss affordance (`accessibility.md › Cognitive`), and zero glass-on-glass nesting.
public struct TransientToastPill: View {
    let toast: TransientToastState
    let language: AppLanguage
    var onGlassSurface: Bool = false
    var onUndo: ((UUID) -> Void)? = nil
    var onDismiss: (() -> Void)? = nil

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    public init(
        toast: TransientToastState,
        language: AppLanguage,
        onGlassSurface: Bool = false,
        onUndo: ((UUID) -> Void)? = nil,
        onDismiss: (() -> Void)? = nil
    ) {
        self.toast = toast
        self.language = language
        self.onGlassSurface = onGlassSurface
        self.onUndo = onUndo
        self.onDismiss = onDismiss
    }

    public init(message: String, language: AppLanguage = .english, onGlassSurface: Bool = false) {
        self.toast = TransientToastState(message: message, undoActionId: nil)
        self.language = language
        self.onGlassSurface = onGlassSurface
    }

    public var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "checkmark.circle.fill")
                .font(.callout.weight(.semibold))
                .foregroundStyle(.green)
                .accessibilityHidden(true)

            Text(toast.message)
                .font(.callout.weight(.medium))
                .foregroundStyle(.primary)
                .lineLimit(1)

            if let undoId = toast.undoActionId, let onUndo {
                Button(L10n.t("action.undo", language: language)) {
                    onUndo(undoId)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }

            if let onDismiss {
                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                        .font(.caption2.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .frame(width: 20, height: 20)
                        .contentShape(Circle())
                }
                .buttonStyle(TactilePressButtonStyle())
                .accessibilityLabel(L10n.t("action.dismiss", language: language))
            }
        }
        .padding(.leading, 12)
        .padding(.trailing, onDismiss != nil ? 8 : 12)
        .padding(.vertical, 6)
        .forgeCueGlassCapsule(
            interactive: toast.undoActionId != nil,
            onGlassSurface: onGlassSurface,
            reduceTransparency: reduceTransparency,
            increasedContrast: contrast == .increased,
            colorScheme: colorScheme
        )
    }
}

/// Host-scoped confirmation alert modifier preventing simultaneous duplicate alerts across scenes
/// (`modality.md › Best practices`, `alerts.md › Best practices`).
public struct HostScopedConfirmationModifier: ViewModifier {
    @Bindable var store: AppStore
    let host: PresentationHost
    @State private var cachedConfirmationTitle: String = ""
    @Environment(\.undoManager) private var undoManager

    public init(store: AppStore, host: PresentationHost) {
        self.store = store
        self.host = host
    }

    public func body(content: Content) -> some View {
        let lang = store.effectiveLanguage
        let activeConfirmation = store.pendingConfirmation?.host == host ? store.pendingConfirmation : nil
        let resolvedTitle = activeConfirmation.map { confirmationTitle(for: $0, lang: lang) } ?? cachedConfirmationTitle

        content
            .onChange(of: store.pendingConfirmation) { _, newValue in
                if let newValue, newValue.host == host {
                    cachedConfirmationTitle = confirmationTitle(for: newValue, lang: lang)
                }
            }
            .alert(
                L10n.t("alert.delete_remote.title", language: lang),
                isPresented: Binding(
                    get: { store.pendingRemoteDelete?.host == host },
                    set: { if !$0 && store.pendingRemoteDelete?.host == host { store.pendingRemoteDelete = nil } }
                ),
                presenting: store.pendingRemoteDelete?.host == host ? store.pendingRemoteDelete : nil
            ) { _ in
                Button(L10n.t("action.cancel", language: lang), role: .cancel) {
                    store.pendingRemoteDelete = nil
                }
                Button(L10n.t("alert.delete_remote.confirm", language: lang), role: .destructive) {
                    Task { await store.confirmPendingRemoteDelete() }
                }
            } message: { pending in
                Text(L10n.f("alert.delete_remote.message", language: lang, pending.displayTitle))
            }
            .alert(
                resolvedTitle,
                isPresented: Binding(
                    get: { store.pendingConfirmation?.host == host },
                    set: { if !$0 && store.pendingConfirmation?.host == host { store.pendingConfirmation = nil } }
                ),
                presenting: activeConfirmation
            ) { pending in
                Button(L10n.t("action.cancel", language: lang), role: .cancel) {
                    store.pendingConfirmation = nil
                }
                Button(confirmButtonTitle(pending, lang: lang), role: isDestructive(pending) ? .destructive : nil) {
                    Task { await store.confirmPendingAction(undoManager: undoManager) }
                }
            } message: { pending in
                Text(confirmationMessage(pending, lang: lang))
            }
    }

    private func confirmationTitle(for pending: PendingConfirmation, lang: AppLanguage) -> String {
        switch pending {
        case .markAllRead:
            return L10n.t("alert.mark_all_read.title", language: lang)
        case .resetSettings:
            return L10n.t("alert.reset_settings.title", language: lang)
        case .resetConfigFile:
            return L10n.t("alert.reset_file.title", language: lang)
        case .clearPortableFilters:
            return L10n.t("alert.clear_filters.title", language: lang)
        }
    }

    private func confirmButtonTitle(_ pending: PendingConfirmation, lang: AppLanguage) -> String {
        switch pending {
        case .markAllRead:
            return L10n.t("action.mark_all_read", language: lang)
        case .resetSettings:
            return L10n.t("settings.reset_settings", language: lang)
        case .resetConfigFile:
            return L10n.t("settings.reset_file", language: lang)
        case .clearPortableFilters:
            return L10n.t("filters.clear_all", language: lang)
        }
    }

    private func confirmationMessage(_ pending: PendingConfirmation, lang: AppLanguage) -> String {
        switch pending {
        case .markAllRead(let count, _):
            return L10n.plural("alert.mark_all_read.message", count: count, language: lang)
        case .resetSettings:
            return L10n.t("alert.reset_settings.message", language: lang)
        case .resetConfigFile:
            return L10n.t("alert.reset_file.message", language: lang)
        case .clearPortableFilters(let count, _):
            return L10n.plural("alert.clear_filters.message", count: count, language: lang)
        }
    }

    private func isDestructive(_ pending: PendingConfirmation) -> Bool {
        switch pending {
        case .resetSettings, .resetConfigFile, .clearPortableFilters:
            return true
        case .markAllRead:
            return false
        }
    }
}
