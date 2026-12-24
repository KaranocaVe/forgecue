import ForgeCueFFI
import SwiftUI

/// Native macOS Internet Accounts-style master-detail Accounts pane inside Settings.
///
/// Left column lists enrolled Forge accounts with standard `+` / `−` action bar beneath;
/// right column displays full account details, Primary toggle, Scope inspection, SSO status,
/// web links, and sign-out controls.
public struct AccountsSettingsPane: View {
    @Bindable var store: AppStore
    @State private var selectedAccountId: String?
    @State private var confirmRemoveAccount: FfiAccount?

    public init(store: AppStore) {
        self.store = store
    }

    private var activeAccount: FfiAccount? {
        if let id = selectedAccountId,
           let match = store.snapshot.accounts.first(where: { $0.id == id })
        {
            return match
        }
        return store.snapshot.accounts.first
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        HStack(spacing: 0) {
            // Leading account source list + bottom +/- list action strip (`buttons.md › Square buttons`)
            VStack(spacing: 0) {
                List(selection: $selectedAccountId) {
                    ForEach(store.snapshot.accounts, id: \.id) { account in
                        let bucket = store.snapshot.accountNotifications.first(where: { $0.accountId == account.id })
                        HStack(spacing: 8) {
                            Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                                .foregroundStyle(.secondary)
                                .frame(width: 18)
                            VStack(alignment: .leading, spacing: 2) {
                                HStack(spacing: 4) {
                                    Text("@\(account.login)")
                                        .font(.body.weight(account.isPrimary ? .semibold : .regular))
                                        .lineLimit(1)
                                    if account.isPrimary {
                                        Image(systemName: "star.fill")
                                            .font(.caption)
                                            .foregroundStyle(.secondary)
                                            .accessibilityLabel(L10n.t("accounts.primary", language: lang))
                                    }
                                }
                                Text(account.hostname)
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                            Spacer()
                            if bucket?.error != nil || bucket?.ssoRequired == true {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .font(.caption)
                                    .foregroundStyle(.orange)
                            }
                        }
                        .padding(.vertical, 2)
                        .tag(account.id)
                    }
                }
                .listStyle(.sidebar)
                .onAppear {
                    if selectedAccountId == nil {
                        selectedAccountId = store.snapshot.accounts.first?.id
                    }
                }
                .onChange(of: store.snapshot.accounts) { _, accounts in
                    if let current = selectedAccountId,
                       !accounts.contains(where: { $0.id == current })
                    {
                        selectedAccountId = accounts.first?.id
                    } else if selectedAccountId == nil {
                        selectedAccountId = accounts.first?.id
                    }
                }

                Divider()

                HStack(spacing: 4) {
                    Menu {
                        Button("GitHub") { store.presentingAddAccountForge = "github" }
                        Button("GitLab") { store.presentingAddAccountForge = "gitlab" }
                        Button("Gitea / Forgejo / Codeberg") { store.presentingAddAccountForge = "gitea" }
                        Button("Bitbucket Cloud") { store.presentingAddAccountForge = "bitbucket" }
                    } label: {
                        Image(systemName: "plus")
                            .frame(width: 24, height: 22)
                    }
                    .menuStyle(.borderlessButton)
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .help(L10n.t("accounts.add_button", language: lang))
                    .accessibilityLabel(L10n.t("accounts.add_button", language: lang))

                    Button {
                        if let acct = activeAccount {
                            confirmRemoveAccount = acct
                        }
                    } label: {
                        Image(systemName: "minus")
                            .frame(width: 24, height: 22)
                    }
                    .buttonStyle(.borderless)
                    .disabled(activeAccount == nil)
                    .help(L10n.t("accounts.sign_out", language: lang))
                    .accessibilityLabel(L10n.t("accounts.sign_out", language: lang))

                    Spacer()
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 6)
            }
            .frame(width: 210)

            Divider()

            // Trailing detail form
            if let account = activeAccount {
                accountDetailForm(account: account, lang: lang)
            } else {
                ContentUnavailableView {
                    Label(L10n.t("empty.welcome.title", language: lang), systemImage: "person.crop.circle.badge.plus")
                } description: {
                    Text(L10n.t("empty.welcome.subtitle", language: lang))
                } actions: {
                    Button(L10n.t("accounts.add_button", language: lang)) {
                        store.presentingAddAccountForge = "github"
                    }
                    .buttonStyle(.borderedProminent)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .frame(width: 660, height: 480)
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

    private func accountDetailForm(account: FfiAccount, lang: AppLanguage) -> some View {
        let bucket = store.snapshot.accountNotifications.first(where: { $0.accountId == account.id })
        let hasBadCreds = bucket?.error?.kind == "BAD_CREDENTIALS"

        return Form {
            Section(L10n.t("accounts.section.identity", language: lang)) {
                LabeledContent(L10n.t("accounts.field.account", language: lang)) {
                    Text(account.displayName ?? "@\(account.login)")
                }
                LabeledContent(L10n.t("accounts.field.handle", language: lang)) {
                    Text("@\(account.login)")
                        .foregroundStyle(.secondary)
                }
                LabeledContent(L10n.t("accounts.field.forge", language: lang)) {
                    Text("\(PresentationMapping.forgeDisplayName(account.forge)) · \(account.hostname)")
                        .foregroundStyle(.secondary)
                }
                LabeledContent(L10n.t("accounts.field.method", language: lang)) {
                    Text(account.methodCompact)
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
                            store.presentingAddAccountForge = account.forge
                        }
                        .buttonStyle(.borderedProminent)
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

            Section(L10n.t("accounts.section.shortcuts", language: lang)) {
                HStack(spacing: 8) {
                    Button(L10n.t("menu.open_web_notifications", language: lang)) {
                        store.openAccountWebShortcut("notifications", accountId: account.id)
                    }
                    Button(L10n.t("accounts.web_issues", language: lang)) {
                        store.openAccountWebShortcut("issues", accountId: account.id)
                    }
                    Button(L10n.t("accounts.web_pulls", language: lang)) {
                        store.openAccountWebShortcut("pulls", accountId: account.id)
                    }
                }
            }
        }
        .formStyle(.grouped)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
