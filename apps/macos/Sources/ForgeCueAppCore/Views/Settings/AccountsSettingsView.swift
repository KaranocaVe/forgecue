import ForgeCueFFI
import SwiftUI

/// Modern macOS 27 Internet Accounts -> Apple Account drill-down pane inside Settings.
///
/// Modeled directly on Apple's `48_add-your-email-and-other-accounts` (grouped account list
/// with rounded service badges, disclosure chevrons, and `Add Account…` button) pushing via
/// `NavigationStack` into `12_manage-appleaccount-settings` (centered circular avatar/badge
/// hero + grouped Identity, SSO, Token Permissions, Web Shortcuts, and Sign Out sections).
public struct AccountsSettingsView: View {
    @Bindable var store: AppStore
    @State private var confirmRemoveAccount: FfiAccount?
    @State private var inspectedAccountId: String?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        Group {
            if let id = inspectedAccountId, let account = store.account(for: id) {
                accountDetailView(account: account, lang: lang)
            } else if store.snapshot.accounts.isEmpty {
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
        .onChange(of: store.snapshot.accounts) { _, accounts in
            if let id = inspectedAccountId, !accounts.contains(where: { $0.id == id }) {
                inspectedAccountId = nil
            }
        }
        .frame(width: 580, height: 500)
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

    // MARK: - Root Internet Accounts List (`48_add-your-email-and-other-accounts`)

    private func accountsListView(lang: AppLanguage) -> some View {
        Form {
            Section {
                ForEach(store.snapshot.accounts, id: \.id) { account in
                    let bucket = store.snapshot.accountNotifications.first(where: { $0.accountId == account.id })
                    let needsAttention = bucket?.error != nil || bucket?.ssoRequired == true

                    Button {
                        if reduceMotion {
                            inspectedAccountId = account.id
                        } else {
                            withAnimation(.easeInOut(duration: 0.18)) {
                                inspectedAccountId = account.id
                            }
                        }
                    } label: {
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
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }

                            Spacer(minLength: 8)

                            if needsAttention {
                                Image(systemName: "exclamationmark.triangle.fill")
                                    .foregroundStyle(.orange)
                                    .help(L10n.t("accounts.status.attention", language: lang))
                            }

                            Image(systemName: "chevron.right")
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(.tertiary)
                        }
                        .padding(.vertical, 4)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            } footer: {
                HStack(alignment: .center, spacing: 12) {
                    Text(L10n.t("accounts.manage_hint", language: lang))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)

                    Menu(L10n.t("accounts.add_button", language: lang)) {
                        Button("GitHub") { store.presentAddAccountSheet(forge: "github", host: .settings) }
                        Button("GitLab") { store.presentAddAccountSheet(forge: "gitlab", host: .settings) }
                        Button("Gitea / Forgejo / Codeberg") { store.presentAddAccountSheet(forge: "gitea", host: .settings) }
                        Button("Bitbucket Cloud") { store.presentAddAccountSheet(forge: "bitbucket", host: .settings) }
                    }
                    .fixedSize()
                }
                .padding(.top, 8)
            }
        }
        .formStyle(.grouped)
    }

    // MARK: - Apple Account Detail View (`12_manage-appleaccount-settings`)

    private func accountDetailView(account: FfiAccount, lang: AppLanguage) -> some View {
        let bucket = store.snapshot.accountNotifications.first(where: { $0.accountId == account.id })
        let hasBadCreds = bucket?.error?.kind == "BAD_CREDENTIALS"

        return VStack(spacing: 0) {
            // Clean inline back bar (never collides with Settings NSToolbar tabs)
            HStack {
                Button {
                    if reduceMotion {
                        inspectedAccountId = nil
                    } else {
                        withAnimation(.easeInOut(duration: 0.18)) {
                            inspectedAccountId = nil
                        }
                    }
                } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "chevron.left")
                            .font(.subheadline.weight(.semibold))
                        Text(L10n.t("settings.pane.accounts", language: lang))
                            .font(.body)
                    }
                }
                .buttonStyle(.plain)
                .foregroundStyle(Color.accentColor)

                Spacer()
            }
            .padding(.horizontal, 20)
            .padding(.top, 14)
            .padding(.bottom, 4)

            // Centered Apple Account hero directly on canvas (`12_manage-appleaccount-settings`)
            VStack(spacing: 7) {
                ZStack(alignment: .bottomTrailing) {
                    CircularAvatarView(
                        urlString: account.avatarUrl,
                        seed: account.displayName ?? account.login,
                        size: 64,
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
                            .strokeBorder(Color(nsColor: .windowBackgroundColor), lineWidth: 2)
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
            .padding(.bottom, 6)

            Form {
                Section(L10n.t("accounts.section.identity", language: lang)) {
                    LabeledContent(L10n.t("accounts.field.forge", language: lang)) {
                        Text(PresentationMapping.forgeDisplayName(account.forge))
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
                                store.presentAddAccountSheet(forge: account.forge, host: .settings)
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

                Section {
                    Button(L10n.t("accounts.sign_out", language: lang), role: .destructive) {
                        confirmRemoveAccount = account
                    }
                }
            }
            .formStyle(.grouped)
        }
    }
}
