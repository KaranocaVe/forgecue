import ForgeCueFFI
import SwiftUI

/// Native macOS Settings Accounts pane using a real `NavigationStack` for drill-down.
///
/// Replaces hand-rolled fake back bars with authentic macOS push navigation from the
/// grouped Internet Accounts list into the centered Apple Account detail view.
public struct AccountsSettingsView: View {
    @Bindable var store: AppStore
    @State private var confirmRemoveAccount: FfiAccount?
    @State private var navigationPath: [String] = []

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        NavigationStack(path: $navigationPath) {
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
                } else {
                    accountsListView(lang: lang)
                }
            }
            .navigationTitle(SettingsPane.accounts.title(language: lang))
            .navigationDestination(for: String.self) { accountId in
                if let account = store.account(for: accountId) {
                    accountDetailView(account: account, lang: lang)
                }
            }
        }
        .onChange(of: store.snapshot.accounts) { _, accounts in
            navigationPath.removeAll { id in !accounts.contains(where: { $0.id == id }) }
        }
        .frame(width: 560)
        .frame(minHeight: 480, idealHeight: 540)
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
            Text(L10n.f("alert.sign_out.message", language: lang, acct.login, acct.hostname))
        }
    }

    // MARK: - Root Internet Accounts List

    private func accountsListView(lang: AppLanguage) -> some View {
        Form {
            Section {
                ForEach(store.snapshot.accounts, id: \.id) { account in
                    let bucket = store.bucket(for: account.id)
                    let needsAttention = bucket?.error != nil || bucket?.ssoRequired == true

                    NavigationLink(value: account.id) {
                        HStack(spacing: 12) {
                            CategoryIconBadge(
                                symbolName: PresentationMapping.forgeSymbol(account.forge),
                                tint: PresentationMapping.forgeTint(account.forge),
                                size: 34,
                                iconScale: 0.48
                            )

                            VStack(alignment: .leading, spacing: 2) {
                                HStack(spacing: 6) {
                                    Text(account.displayName ?? "@\(account.login)")
                                        .font(.body.weight(.medium))
                                        .foregroundStyle(.primary)
                                        .lineLimit(1)

                                    if account.isPrimary {
                                        Text(L10n.t("accounts.primary", language: lang))
                                            .font(.caption.weight(.medium))
                                            .foregroundStyle(.secondary)
                                            .padding(.horizontal, 7)
                                            .padding(.vertical, 1.5)
                                            .background(Color.primary.opacity(0.07), in: Capsule())
                                    }
                                }

                                Text("\(PresentationMapping.forgeDisplayName(account.forge)) · @\(account.login) · \(PresentationMapping.displayHost(account.hostname))")
                                    .font(.callout)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }

                            Spacer(minLength: 8)

                            if needsAttention {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .foregroundStyle(.orange)
                                    .help(L10n.t("accounts.status.attention", language: lang))
                            }
                        }
                        .padding(.vertical, 3)
                    }
                }
            } footer: {
                HStack(alignment: .center, spacing: 12) {
                    Text(L10n.t("accounts.manage_hint", language: lang))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)

                    Menu(L10n.t("accounts.add_button", language: lang)) {
                        ForEach(providerGroups, id: \.category) { group in
                            Section(L10n.sourceCategoryTitle(group.category, language: lang)) {
                                ForEach(group.providers, id: \.id) { provider in
                                    Button(provider.displayName) {
                                        store.presentAddAccountSheet(forge: provider.id, host: .settings)
                                    }
                                }
                            }
                        }
                    }
                    .fixedSize()
                }
                .padding(.top, 8)
            }
        }
        .formStyle(.grouped)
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

    // MARK: - Apple Account Detail View

    private func accountDetailView(account: FfiAccount, lang: AppLanguage) -> some View {
        let bucket = store.bucket(for: account.id)
        let hasBadCreds = bucket?.error?.kind == "BAD_CREDENTIALS"

        return Form {
            Section {
                VStack(spacing: 8) {
                    ZStack(alignment: .bottomTrailing) {
                        CircularAvatarView(
                            urlString: account.avatarUrl,
                            seed: account.displayName ?? account.login,
                            size: 62,
                            customTint: PresentationMapping.forgeTint(account.forge)
                        )
                        CategoryIconBadge(
                            symbolName: PresentationMapping.forgeSymbol(account.forge),
                            tint: PresentationMapping.forgeTint(account.forge),
                            size: 22,
                            iconScale: 0.52
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: 6, style: .continuous)
                                .strokeBorder(Color(nsColor: .controlBackgroundColor), lineWidth: 2)
                        )
                        .offset(x: 3, y: 3)
                    }

                    Text(account.displayName ?? "@\(account.login)")
                        .font(.title3.weight(.bold))

                    Text("@\(account.login) · \(PresentationMapping.displayHost(account.hostname))")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 6)
            }

            Section(L10n.t("accounts.section.identity", language: lang)) {
                LabeledContent(L10n.t("accounts.field.forge", language: lang)) {
                    Text(PresentationMapping.forgeDisplayName(account.forge))
                        .foregroundStyle(.secondary)
                }
                LabeledContent(L10n.t("accounts.field.method", language: lang)) {
                    Text(account.methodCompact)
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

                    if hasBadCreds {
                        Button(L10n.t("accounts.reauthenticate", language: lang)) {
                            store.presentAddAccountSheet(forge: account.forge, host: .settings)
                        }
                        .buttonStyle(.borderedProminent)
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
                        Text(L10n.urgencyLabel("normal", language: lang)).tag("normal")
                        Text(L10n.urgencyLabel("high", language: lang)).tag("high")
                        Text(L10n.urgencyLabel("urgent", language: lang)).tag("urgent")
                    }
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
                        Text(L10n.t("accounts.scopes.cli_hint", language: lang))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                    }

                    LabeledContent(L10n.t("accounts.scopes.granted", language: lang)) {
                        if account.scopeStatus.granted.isEmpty {
                            Text(L10n.t("accounts.scopes.none", language: lang))
                                .foregroundStyle(.tertiary)
                        } else {
                            Text(account.scopeStatus.granted.joined(separator: ", "))
                                .font(.callout.monospaced())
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
                Button(L10n.t("accounts.sign_out", language: lang), role: .destructive) {
                    confirmRemoveAccount = account
                }
            }
        }
        .formStyle(.grouped)
        .navigationTitle("@\(account.login)")
    }
}
