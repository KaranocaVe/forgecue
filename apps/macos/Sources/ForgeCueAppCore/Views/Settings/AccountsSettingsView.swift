import AppKit
import ForgeCueFFI
import SwiftUI

/// Native macOS Settings Accounts pane modeled on Apple Mail, Calendar, and Xcode Settings → Accounts.
///
/// Dynamic HIG invariants:
/// - Uniform `640pt` width across empty and populated states (zero horizontal Settings window jump).
/// - `ScrollViewReader` keeps arrow-key selections scrolled into view; `Delete`/`Backspace` (`⌫`)
///   opens Sign Out confirmation (`the-menu-bar.md › Edit menu`).
/// - Accent-adaptive focused selection contrast (`alternateSelectedControlTextColor`) and clean hover resets.
public struct AccountsSettingsView: View {
    @Bindable var store: AppStore
    @State private var selectedAccountId: String?
    @State private var confirmRemoveAccount: FfiAccount?
    @State private var refreshingAccountId: String?
    @FocusState private var isAccountListFocused: Bool
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.colorSchemeContrast) private var contrast

    public init(store: AppStore) {
        self.store = store
    }

    private var selectedAccount: FfiAccount? {
        if let id = selectedAccountId, let acct = store.account(for: id) {
            return acct
        }
        return store.primaryAccount ?? store.snapshot.accounts.first
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        Group {
            if store.snapshot.accounts.isEmpty {
                ContentUnavailableView {
                    Label(L10n.t("empty.welcome.title", language: lang), systemImage: "person.crop.circle.badge.plus")
                } description: {
                    Text(L10n.t("empty.welcome.subtitle", language: lang))
                } actions: {
                    Button(L10n.t("accounts.add_button", language: lang)) {
                        store.presentAddAccountSheet(forge: "github", host: .settings)
                    }
                    .buttonStyle(.borderedProminent)
                }
                .frame(width: 640)
                .frame(minHeight: 520, idealHeight: 580)
            } else {
                VStack(spacing: 0) {
                    Divider()
                    HStack(alignment: .top, spacing: 0) {
                        accountsMasterCard(lang: lang)
                            .frame(width: 214)
                            .padding(.leading, 20)
                            .padding(.vertical, 20)

                        if let account = selectedAccount {
                            accountDetailView(account: account, lang: lang)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                        } else {
                            ContentUnavailableView {
                                Label(L10n.t("settings.pane.accounts", language: lang), systemImage: "person.crop.circle")
                            }
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                    }
                }
                .frame(width: 640)
                .frame(minHeight: 540, idealHeight: 620)
            }
        }
        .onAppear {
            syncSelection(accounts: store.snapshot.accounts)
        }
        .onChange(of: store.snapshot.accounts) { oldAccounts, newAccounts in
            let oldIds = Set(oldAccounts.map(\.id))
            if let added = newAccounts.first(where: { !oldIds.contains($0.id) }) {
                selectedAccountId = added.id
            } else {
                syncSelection(accounts: newAccounts)
            }
        }
        .alert(
            L10n.t("alert.sign_out.title", language: lang),
            isPresented: Binding(
                get: { confirmRemoveAccount != nil },
                set: { if !$0 { confirmRemoveAccount = nil } }
            ),
            presenting: confirmRemoveAccount
        ) { acct in
            Button(L10n.t("action.cancel", language: lang), role: .cancel) {}
            Button(L10n.t("accounts.sign_out", language: lang), role: .destructive) {
                Task { await store.removeAccount(acct.id) }
            }
        } message: { acct in
            Text(L10n.f(
                "alert.sign_out.message",
                language: lang,
                PresentationMapping.displayAccountHandle(acct),
                PresentationMapping.displayHost(acct.hostname, forge: acct.forge)
            ))
        }
    }

    private func syncSelection(accounts: [FfiAccount]) {
        if let id = selectedAccountId, accounts.contains(where: { $0.id == id }) {
            return
        }
        selectedAccountId = (store.primaryAccount ?? accounts.first)?.id
    }

    private func moveAccountSelection(delta: Int) {
        let accounts = store.snapshot.accounts
        guard !accounts.isEmpty else { return }
        if let currentId = selectedAccount?.id,
           let idx = accounts.firstIndex(where: { $0.id == currentId })
        {
            let next = max(0, min(accounts.count - 1, idx + delta))
            selectedAccountId = accounts[next].id
        } else {
            selectedAccountId = accounts.first?.id
        }
    }

    // MARK: - Inset Rounded Master Account Card + Standard macOS `+` / `−` Strip

    private func accountsMasterCard(lang: AppLanguage) -> some View {
        let cardShape = RoundedRectangle(cornerRadius: 12, style: .continuous)
        let cardFill = colorScheme == .dark
            ? Color.white.opacity(0.05)
            : Color(nsColor: .controlBackgroundColor)
        let borderOpacity: Double = (contrast == .increased)
            ? 0.48
            : (colorScheme == .dark ? 0.14 : 0.35)

        return VStack(spacing: 0) {
            ScrollView {
                ScrollViewReader { proxy in
                    LazyVStack(spacing: 2) {
                        ForEach(store.snapshot.accounts, id: \.id) { account in
                            let bucket = store.bucket(for: account.id)
                            let needsAttention = bucket?.error != nil || bucket?.ssoRequired == true
                            let isSelected = selectedAccount?.id == account.id

                            AccountMasterRow(
                                account: account,
                                isSelected: isSelected,
                                isListFocused: isAccountListFocused,
                                needsAttention: needsAttention,
                                lang: lang
                            ) {
                                selectedAccountId = account.id
                                isAccountListFocused = true
                            }
                            .id(account.id)
                        }
                    }
                    .padding(6)
                    .onChange(of: selectedAccountId) { _, newId in
                        if let newId {
                            proxy.scrollTo(newId)
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .focusable()
            .focused($isAccountListFocused)
            .focusEffectDisabled()
            .onKeyPress(.downArrow) {
                moveAccountSelection(delta: 1)
                return .handled
            }
            .onKeyPress(.upArrow) {
                moveAccountSelection(delta: -1)
                return .handled
            }
            .onKeyPress(.delete) {
                guard let acct = selectedAccount else { return .ignored }
                confirmRemoveAccount = acct
                return .handled
            }

            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(0.55))
                .frame(height: 0.5)

            HStack(spacing: 0) {
                Menu {
                    ForEach(providerGroups, id: \.category) { group in
                        Section(L10n.sourceCategoryTitle(group.category, language: lang)) {
                            ForEach(group.providers, id: \.id) { provider in
                                Button(provider.displayName) {
                                    store.presentAddAccountSheet(forge: provider.id, host: .settings)
                                }
                            }
                        }
                    }
                } label: {
                    Image(systemName: "plus")
                        .font(.callout.weight(.medium))
                        .foregroundStyle(.primary.opacity(0.85))
                        .frame(width: 28, height: 24)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .help(L10n.t("tooltip.add_account", language: lang))
                .accessibilityLabel(L10n.t("accounts.add_button", language: lang))

                Rectangle()
                    .fill(Color(nsColor: .separatorColor).opacity(0.55))
                    .frame(width: 0.5, height: 14)

                Button {
                    if let acct = selectedAccount {
                        confirmRemoveAccount = acct
                    }
                } label: {
                    Image(systemName: "minus")
                        .font(.callout.weight(.medium))
                        .foregroundStyle(.primary.opacity(selectedAccount == nil ? 0.35 : 0.85))
                        .frame(width: 28, height: 24)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .disabled(selectedAccount == nil)
                .help(L10n.t("tooltip.remove_account", language: lang))
                .accessibilityLabel(L10n.t("accounts.sign_out", language: lang))

                Spacer()
            }
            .padding(.horizontal, 4)
            .frame(height: 28)
            .background(
                colorScheme == .dark
                    ? Color.white.opacity(0.03)
                    : Color.black.opacity(0.025)
            )
        }
        .background(cardFill, in: cardShape)
        .clipShape(cardShape)
        .overlay(
            cardShape.strokeBorder(
                Color(nsColor: .separatorColor).opacity(borderOpacity),
                lineWidth: contrast == .increased ? 1 : 0.5
            )
        )
    }

    private var providerGroups: [(category: String, providers: [FfiProviderDescriptor])] {
        var order: [String] = []
        var grouped: [String: [FfiProviderDescriptor]] = [:]
        for p in store.providers {
            if grouped[p.category] == nil {
                order.append(p.category)
            }
            grouped[p.category, default: []].append(p)
        }
        return order.compactMap { cat in
            guard let items = grouped[cat], !items.isEmpty else { return nil }
            return (cat, items)
        }
    }

    // MARK: - Right Account Detail Grouped Form

    private func accountDetailView(account: FfiAccount, lang: AppLanguage) -> some View {
        let bucket = store.bucket(for: account.id)
        let acctError = bucket?.error
        let hasBadCreds = acctError?.kind == "BAD_CREDENTIALS" || acctError?.kind == "MISSING_SCOPES"
        let handle = PresentationMapping.displayAccountHandle(account)
        let trimmedDisplayName = account.displayName?.trimmingCharacters(in: .whitespacesAndNewlines)
        let hasDistinctDisplayName = {
            guard let name = trimmedDisplayName, !name.isEmpty else { return false }
            return name.caseInsensitiveCompare(handle) != .orderedSame
                && name.caseInsensitiveCompare(account.login) != .orderedSame
        }()
        let headerTitle = hasDistinctDisplayName ? (trimmedDisplayName ?? handle) : handle
        let hostText = PresentationMapping.displayHost(account.hostname, forge: account.forge)
        let headerSubtitle = hasDistinctDisplayName ? "\(handle) · \(hostText)" : hostText
        let providerName = PresentationMapping.providerDisplayName(for: account.forge, providers: store.providers)
        let isRefreshing = (refreshingAccountId == account.id)

        return Form {
            Section {
                VStack(spacing: 8) {
                    ZStack(alignment: .bottomTrailing) {
                        let badgeTint = PresentationMapping.forgeTint(account.forge)
                        let avatarSeed = hasDistinctDisplayName ? (trimmedDisplayName ?? account.login) : account.login
                        ZStack(alignment: .bottomTrailing) {
                            CircularAvatarView(
                                urlString: account.avatarUrl,
                                seed: avatarSeed,
                                size: 56,
                                customTint: PresentationMapping.avatarTint(for: avatarSeed, avoiding: badgeTint)
                            )
                            Circle()
                                .frame(width: 24, height: 24)
                                .offset(x: 4, y: 4)
                                .blendMode(.destinationOut)
                        }
                        .compositingGroup()

                        ZStack {
                            Circle()
                                .fill(SidebarSmartTile.accessibleTileColor(for: badgeTint, colorScheme: colorScheme))
                            Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                                .font(.caption2.weight(.bold))
                                .foregroundStyle(.white)
                        }
                        .frame(width: 20, height: 20)
                        .offset(x: 2, y: 2)
                        .accessibilityHidden(true)
                    }

                    Text(headerTitle)
                        .font(.title3.weight(.bold))
                        .multilineTextAlignment(.center)
                        .accessibilityAddTraits(.isHeader)

                    Text(headerSubtitle)
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 6)
            }

            if let acctError {
                Section(L10n.t("accounts.section.error", language: lang)) {
                    VStack(alignment: .leading, spacing: 8) {
                        Label(L10n.errorTitle(acctError.kind, language: lang), systemImage: "exclamationmark.triangle.fill")
                            .font(.body.weight(.semibold))
                            .foregroundStyle(
                                colorScheme == .light
                                    ? Color.orange.mix(with: .black, by: 0.14)
                                    : Color.orange.mix(with: .white, by: 0.16)
                            )
                        Text(L10n.errorDescription(acctError.kind, language: lang))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                        FlowLayout(spacing: 8, lineSpacing: 8) {
                            Button(L10n.t("action.retry", language: lang)) {
                                Task { await store.refreshNow(force: true) }
                            }
                            if hasBadCreds {
                                Button(L10n.t("accounts.reauthenticate", language: lang)) {
                                    store.presentAddAccountSheet(
                                        forge: account.forge,
                                        hostname: account.hostname,
                                        host: .settings
                                    )
                                }
                                .buttonStyle(.borderedProminent)
                            }
                        }
                        .padding(.top, 2)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 2)
                }
            }

            Section(L10n.t("accounts.section.identity", language: lang)) {
                LabeledContent(L10n.t("accounts.field.forge", language: lang)) {
                    Text(providerName)
                        .foregroundStyle(.secondary)
                }
                LabeledContent(L10n.t("accounts.field.method", language: lang)) {
                    Text(L10n.authMethodLabel(account.methodSlug, language: lang))
                        .foregroundStyle(.secondary)
                }
                LabeledContent(L10n.t("accounts.read_state.label", language: lang)) {
                    Text(
                        account.capabilities.readStateOwnership == "local_watermark"
                            ? L10n.t("accounts.read_state.local_watermark", language: lang)
                            : L10n.t("accounts.read_state.server", language: lang)
                    )
                    .foregroundStyle(.secondary)
                }

                HStack {
                    if account.isPrimary {
                        Label(L10n.t("accounts.primary", language: lang), systemImage: "star.fill")
                            .foregroundStyle(.secondary)
                    } else {
                        Button(L10n.t("accounts.set_primary", language: lang)) {
                            Task { await store.setPrimaryAccount(account.id) }
                        }
                    }

                    Spacer()

                    if isRefreshing {
                        ProgressView()
                            .controlSize(.small)
                            .padding(.trailing, 4)
                    }

                    Button(L10n.t("accounts.refresh", language: lang)) {
                        refreshingAccountId = account.id
                        Task {
                            await store.refreshAccountMetadata(account.id)
                            if refreshingAccountId == account.id {
                                refreshingAccountId = nil
                            }
                        }
                    }
                    .disabled(isRefreshing)
                }
            }

            Section(L10n.t("accounts.section.delivery", language: lang)) {
                Toggle(
                    L10n.t("accounts.delivery.include_in_badge", language: lang),
                    isOn: Binding(
                        get: { account.includeInBadge },
                        set: { val in
                            Task {
                                await store.setAccountDeliveryPolicy(
                                    accountId: account.id,
                                    includeInBadge: val,
                                    notifyOs: account.notifyOs,
                                    minNotifyUrgency: account.minNotifyUrgency
                                )
                            }
                        }
                    )
                )

                Toggle(
                    L10n.t("accounts.delivery.notify_os", language: lang),
                    isOn: Binding(
                        get: { account.notifyOs },
                        set: { val in
                            Task {
                                await store.setAccountDeliveryPolicy(
                                    accountId: account.id,
                                    includeInBadge: account.includeInBadge,
                                    notifyOs: val,
                                    minNotifyUrgency: account.minNotifyUrgency
                                )
                            }
                        }
                    )
                )

                if account.notifyOs {
                    Picker(
                        L10n.t("accounts.delivery.min_urgency", language: lang),
                        selection: Binding(
                            get: { account.minNotifyUrgency ?? "any" },
                            set: { val in
                                Task {
                                    await store.setAccountDeliveryPolicy(
                                        accountId: account.id,
                                        includeInBadge: account.includeInBadge,
                                        notifyOs: account.notifyOs,
                                        minNotifyUrgency: val == "any" ? nil : val
                                    )
                                }
                            }
                        )
                    ) {
                        Text(L10n.t("accounts.delivery.min_urgency.any", language: lang)).tag("any")
                        Text(L10n.urgencyLabel("low", language: lang)).tag("low")
                        Text(L10n.urgencyLabel("normal", language: lang)).tag("normal")
                        Text(L10n.urgencyLabel("high", language: lang)).tag("high")
                        Text(L10n.urgencyLabel("urgent", language: lang)).tag("urgent")
                    }
                }

                Button(L10n.t("accounts.delivery.reset_default", language: lang)) {
                    Task { await store.resetAccountDeliveryPolicy(account.id) }
                }
            }

            if bucket?.ssoRequired == true {
                Section(L10n.t("accounts.section.sso", language: lang)) {
                    VStack(alignment: .leading, spacing: 8) {
                        Label(L10n.t("banner.sso_required", language: lang), systemImage: "lock.shield")
                            .foregroundStyle(
                                colorScheme == .light
                                    ? Color.orange.mix(with: .black, by: 0.14)
                                    : Color.orange.mix(with: .white, by: 0.16)
                            )
                        Button(L10n.t("accounts.open_token_settings", language: lang)) {
                            let shortcutKind = (account.methodSlug == "pat") ? "pat" : "settings"
                            store.openAccountWebShortcut(shortcutKind, accountId: account.id)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 2)
                }
            }

            if account.capabilities.oauthScopes {
                Section(L10n.t("accounts.section.scopes", language: lang)) {
                    Label(
                        account.scopeStatus.hasRequired
                            ? L10n.t("accounts.scopes.satisfied", language: lang)
                            : L10n.f(
                                "accounts.scopes.missing",
                                language: lang,
                                account.scopeStatus.missingRequired.joined(separator: ", ")
                            ),
                        systemImage: account.scopeStatus.hasRequired
                            ? "checkmark.shield.fill"
                            : "exclamationmark.shield.fill"
                    )
                    .foregroundStyle(account.scopeStatus.hasRequired ? .green : .orange)

                    if account.scopeStatus.externallyManagedCli {
                        Text(PresentationMapping.formattedTitle(
                            L10n.t("accounts.scopes.cli_hint", language: lang),
                            baseFont: .callout,
                            codeFont: .callout.monospaced()
                        ))
                        .foregroundStyle(.secondary)
                    }

                    LabeledContent(L10n.t("accounts.scopes.granted", language: lang)) {
                        if account.scopeStatus.granted.isEmpty {
                            Text(L10n.t("accounts.scopes.none", language: lang))
                                .foregroundStyle(.tertiary)
                        } else {
                            Text(account.scopeStatus.granted.joined(separator: ", "))
                                .font(.callout.monospaced())
                                .multilineTextAlignment(.trailing)
                                .textSelection(.enabled)
                        }
                    }

                    Button(L10n.t("accounts.open_token_settings", language: lang)) {
                        store.openAccountWebShortcut("settings", accountId: account.id)
                    }
                }
            }

            if let webUrls = store.accountWebUrls(for: account.id),
               webUrls.notifications != nil || webUrls.issues != nil || webUrls.pullRequests != nil
            {
                Section(L10n.t("accounts.section.shortcuts", language: lang)) {
                    FlowLayout(spacing: 8, lineSpacing: 8) {
                        if webUrls.notifications != nil {
                            Button(L10n.t("menu.open_web_notifications", language: lang)) {
                                store.openAccountWebShortcut("notifications", accountId: account.id)
                            }
                        }
                        if webUrls.issues != nil {
                            Button(L10n.t("accounts.web_issues", language: lang)) {
                                store.openAccountWebShortcut("issues", accountId: account.id)
                            }
                        }
                        if webUrls.pullRequests != nil {
                            Button(L10n.t("accounts.web_pulls", language: lang)) {
                                store.openAccountWebShortcut("pulls", accountId: account.id)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }

            Section {
                let destructiveRed = colorScheme == .dark
                    ? Color.red.mix(with: .white, by: 0.32)
                    : Color.red
                Button(role: .destructive) {
                    confirmRemoveAccount = account
                } label: {
                    Text(L10n.t("accounts.sign_out", language: lang))
                        .foregroundStyle(destructiveRed)
                }
            }
        }
        .id(account.id)
        .formStyle(.grouped)
        .forgeCueSplitInnerScrollChrome()
    }
}

/// Native macOS Settings → Accounts master row honoring Apple HIG `focus-and-selection.md`
/// and macOS Accent Color contrast (`alternateSelectedControlTextColor`).
private struct AccountMasterRow: View {
    let account: FfiAccount
    let isSelected: Bool
    let isListFocused: Bool
    let needsAttention: Bool
    let lang: AppLanguage
    let onSelect: () -> Void

    @State private var isHovered: Bool = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.controlActiveState) private var controlActiveState

    var body: some View {
        let isFocusedSelected = isSelected && isListFocused && controlActiveState == .key
        let prominentFg = Color(nsColor: .alternateSelectedControlTextColor)
        let rowShape = RoundedRectangle(cornerRadius: 7, style: .continuous)
        let handle = PresentationMapping.displayAccountHandle(account)
        let titleText: String = {
            if let name = account.displayName?.trimmingCharacters(in: .whitespacesAndNewlines),
               !name.isEmpty,
               name.caseInsensitiveCompare(handle) != .orderedSame,
               name.caseInsensitiveCompare(account.login) != .orderedSame
            {
                return name
            }
            return handle
        }()

        Button(action: onSelect) {
            HStack(spacing: 9) {
                Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                    .font(.body.weight(.semibold))
                    .foregroundStyle(
                        isFocusedSelected
                            ? prominentFg
                            : PresentationMapping.adaptiveForgeTint(account.forge, colorScheme: colorScheme)
                    )
                    .frame(width: 22, height: 22, alignment: .center)
                    .accessibilityHidden(true)

                VStack(alignment: .leading, spacing: 1.5) {
                    Text(titleText)
                        .font(.body.weight(.medium))
                        .foregroundStyle(isFocusedSelected ? prominentFg : Color.primary)
                        .lineLimit(1)

                    Text(PresentationMapping.displayHost(account.hostname, forge: account.forge))
                        .font(.caption)
                        .foregroundStyle(isFocusedSelected ? prominentFg.opacity(0.86) : Color.secondary)
                        .lineLimit(1)
                }

                Spacer(minLength: 4)

                if needsAttention {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .font(.caption)
                        .foregroundStyle(isFocusedSelected ? prominentFg : Color.orange)
                        .help(L10n.t("accounts.status.attention", language: lang))
                } else if account.isPrimary {
                    Image(systemName: "star.fill")
                        .font(.caption2)
                        .foregroundStyle(isFocusedSelected ? prominentFg.opacity(0.92) : Color.secondary)
                        .help(L10n.t("accounts.primary", language: lang))
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(rowFill(isFocusedSelected: isFocusedSelected), in: rowShape)
            .contentShape(rowShape)
        }
        .buttonStyle(.plain)
        .onHover { hovering in
            isHovered = hovering
        }
        .onChange(of: controlActiveState) { _, state in
            if state != .key { isHovered = false }
        }
        .onDisappear { isHovered = false }
        .accessibilityAddTraits(isSelected ? [.isSelected] : [])
    }

    private func rowFill(isFocusedSelected: Bool) -> Color {
        if isFocusedSelected {
            return Color.accentColor
        }
        if isSelected {
            return Color.primary.opacity(colorScheme == .dark ? 0.14 : 0.09)
        }
        if isHovered {
            return Color.primary.opacity(colorScheme == .dark ? 0.06 : 0.04)
        }
        return .clear
    }
}
