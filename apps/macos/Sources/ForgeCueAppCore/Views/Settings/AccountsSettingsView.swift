import ForgeCueFFI
import SwiftUI

/// Native macOS Settings Accounts pane modeled on Apple Mail, Calendar, and Xcode Settings → Accounts.
///
/// Uses a master-detail two-pane split (left account list with `+`/`−` footer bar + right grouped
/// detail form) instead of a `NavigationStack`, avoiding AppKit's toolbar collision where nested
/// back buttons are injected into the `Settings` `TabView` toolbar.
public struct AccountsSettingsView: View {
    @Bindable var store: AppStore
    @State private var selectedAccountId: String?
    @State private var confirmRemoveAccount: FfiAccount?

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
                .frame(width: 560)
                .frame(minHeight: 480, idealHeight: 540)
            } else {
                HStack(spacing: 0) {
                    accountsSidebarPane(lang: lang)
                        .frame(width: 224)

                    Rectangle()
                        .fill(Color(nsColor: .separatorColor).opacity(0.50))
                        .frame(width: 1)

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
                .frame(width: 680)
                .frame(minHeight: 540, idealHeight: 620)
                .background(Color(nsColor: .windowBackgroundColor))
            }
        }
        .onAppear {
            syncSelection(accounts: store.snapshot.accounts)
        }
        .onChange(of: store.snapshot.accounts) { oldAccounts, newAccounts in
            // If a new account was just added, automatically focus it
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

    // MARK: - Left Account List + Standard macOS `+` / `−` Action Strip

    private func accountsSidebarPane(lang: AppLanguage) -> some View {
        VStack(spacing: 0) {
            List(selection: $selectedAccountId) {
                ForEach(store.snapshot.accounts, id: \.id) { account in
                    let bucket = store.bucket(for: account.id)
                    let needsAttention = bucket?.error != nil || bucket?.ssoRequired == true

                    AccountSidebarRow(
                        account: account,
                        isSelected: selectedAccount?.id == account.id,
                        needsAttention: needsAttention,
                        lang: lang
                    )
                    .listRowSeparator(.hidden)
                    .tag(account.id)
                }
            }
            .listStyle(.sidebar)

            Rectangle()
                .fill(Color(nsColor: .separatorColor).opacity(0.45))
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
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(.primary.opacity(0.85))
                        .frame(width: 28, height: 24)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .help(L10n.t("accounts.add_button", language: lang))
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
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(.primary.opacity(selectedAccount == nil ? 0.35 : 0.85))
                        .frame(width: 28, height: 24)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.borderless)
                .disabled(selectedAccount == nil)
                .help(L10n.t("accounts.sign_out", language: lang))
                .accessibilityLabel(L10n.t("accounts.sign_out", language: lang))

                Spacer()
            }
            .padding(.horizontal, 6)
            .frame(height: 30)
            .background(Color(nsColor: .underPageBackgroundColor).opacity(0.35))
        }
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
        let providerName = store.provider(for: account.forge)?.displayName
            ?? PresentationMapping.forgeDisplayName(account.forge)

        return Form {
            Section {
                VStack(spacing: 8) {
                    ZStack(alignment: .bottomTrailing) {
                        let badgeTint = PresentationMapping.forgeTint(account.forge)
                        let avatarSeed = account.displayName ?? account.login
                        CircularAvatarView(
                            urlString: account.avatarUrl,
                            seed: avatarSeed,
                            size: 56,
                            customTint: PresentationMapping.avatarTint(for: avatarSeed, avoiding: badgeTint)
                        )

                        ZStack {
                            Circle()
                                .fill(badgeTint)
                            Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                                .font(.system(size: 10, weight: .bold))
                                .foregroundStyle(.white)
                        }
                        .frame(width: 20, height: 20)
                        .overlay(
                            Circle()
                                .strokeBorder(Color(nsColor: .controlBackgroundColor), lineWidth: 2)
                        )
                        .offset(x: 2, y: 2)
                    }

                    Text(account.displayName ?? handle)
                        .font(.title3.weight(.bold))

                    Text("\(handle) · \(PresentationMapping.displayHost(account.hostname, forge: account.forge))")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 6)
            }

            if let acctError {
                Section(L10n.t("accounts.section.error", language: lang)) {
                    Label(L10n.errorTitle(acctError.kind, language: lang), systemImage: "exclamationmark.triangle.fill")
                        .foregroundStyle(.orange)
                    Text(L10n.errorDescription(acctError.kind, language: lang))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                    HStack {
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

                    Button(L10n.t("accounts.refresh", language: lang)) {
                        Task { await store.refreshAccountMetadata(account.id) }
                    }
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
                    Label(L10n.t("banner.sso_required", language: lang), systemImage: "lock.shield")
                        .foregroundStyle(.orange)
                    Button(L10n.t("accounts.open_token_settings", language: lang)) {
                        store.openAccountWebShortcut("pat", accountId: account.id)
                    }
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
                    HStack(spacing: 8) {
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
                }
            }

            Section {
                Button(role: .destructive) {
                    confirmRemoveAccount = account
                } label: {
                    Text(L10n.t("accounts.sign_out", language: lang))
                        .foregroundStyle(.red)
                }
            }
        }
        .formStyle(.grouped)
    }
}

/// Calm native macOS sidebar row for Settings → Accounts, adapting cleanly to focused blue
/// selection via `@Environment(\.backgroundProminence)` without heavy color blocks.
private struct AccountSidebarRow: View {
    let account: FfiAccount
    let isSelected: Bool
    let needsAttention: Bool
    let lang: AppLanguage

    @Environment(\.backgroundProminence) private var backgroundProminence

    var body: some View {
        let isProminent = isSelected || (backgroundProminence == .increased)

        HStack(spacing: 9) {
            Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(isProminent ? Color.white : PresentationMapping.forgeTint(account.forge))
                .frame(width: 22, height: 22, alignment: .center)

            VStack(alignment: .leading, spacing: 1.5) {
                Text(account.displayName ?? PresentationMapping.displayAccountHandle(account))
                    .font(.body.weight(.medium))
                    .foregroundStyle(isProminent ? Color.white : Color.primary)
                    .lineLimit(1)

                Text(PresentationMapping.displayHost(account.hostname, forge: account.forge))
                    .font(.caption)
                    .foregroundStyle(isProminent ? Color.white.opacity(0.84) : Color.secondary)
                    .lineLimit(1)
            }

            Spacer(minLength: 4)

            if needsAttention {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.caption)
                    .foregroundStyle(isProminent ? Color.white : Color.orange)
                    .help(L10n.t("accounts.status.attention", language: lang))
            } else if account.isPrimary {
                Image(systemName: "star.fill")
                    .font(.system(size: 9.5))
                    .foregroundStyle(isProminent ? Color.white.opacity(0.92) : Color.secondary)
                    .help(L10n.t("accounts.primary", language: lang))
            }
        }
        .padding(.vertical, 3)
    }
}
