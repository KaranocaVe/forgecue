import AppKit
import ForgeCueFFI
import SwiftUI

/// Accounts management screen: primary account star, scope inspection, re-auth, refresh, logout.
public struct AccountsView: View {
    @Bindable var model: AppModel

    public init(model: AppModel) {
        self.model = model
    }

    public var body: some View {
        let lang = model.effectiveLanguage

        VStack(spacing: 0) {
            HStack {
                Text(L10n.t("accounts.title", language: lang))
                    .font(.headline)
                Spacer()
                Menu {
                    Button("GitHub") { model.route = .login("github") }
                    Button("GitLab") { model.route = .login("gitlab") }
                    Button("Gitea / Forgejo / Codeberg") { model.route = .login("gitea") }
                    Button("Bitbucket Cloud") { model.route = .login("bitbucket") }
                } label: {
                    Label(L10n.t("accounts.add", language: lang), systemImage: "plus")
                }
                .controlSize(.small)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)

            Divider()

            ScrollView {
                VStack(spacing: 10) {
                    if model.snapshot.accounts.isEmpty {
                        Text(L10n.t("inbox.no_accounts_subtitle", language: lang))
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .padding(24)
                    } else {
                        ForEach(model.snapshot.accounts, id: \.id) { account in
                            accountCard(account: account, lang: lang)
                        }
                    }
                }
                .padding(12)
            }
        }
    }

    private func accountCard(account: FfiAccount, lang: AppLanguage) -> some View {
        let bucket = model.snapshot.accountNotifications.first(where: { $0.accountId == account.id })
        let hasBadCreds = bucket?.error?.kind == "BAD_CREDENTIALS"

        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                Image(systemName: PresentationMapping.forgeSymbol(account.forge))
                    .font(.title3)
                    .frame(width: 28, height: 28)
                    .background(Color.accentColor.opacity(0.14), in: Circle())

                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 6) {
                        Text(account.displayName ?? "@\(account.login)")
                            .font(.subheadline.weight(.semibold))
                        if account.isPrimary {
                            Text(L10n.t("accounts.primary", language: lang))
                                .font(.caption2)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 1)
                                .background(Color.accentColor.opacity(0.18), in: Capsule())
                        }
                    }
                    Text("@\(account.login) · \(account.hostname) · \(account.methodCompact)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }

                Spacer()

                HStack(spacing: 4) {
                    if !account.isPrimary {
                        Button {
                            Task { await model.setPrimaryAccount(account.id) }
                        } label: {
                            Image(systemName: "star")
                        }
                        .buttonStyle(.borderless)
                        .help(L10n.t("accounts.set_primary", language: lang))
                    }

                    if account.capabilities.oauthScopes {
                        Button {
                            model.route = .accountScopes(account.id)
                        } label: {
                            Image(systemName: account.scopeStatus.hasRequired ? "checkmark.shield" : "exclamationmark.shield")
                                .foregroundStyle(account.scopeStatus.hasRequired ? Color.secondary : Color.orange)
                        }
                        .buttonStyle(.borderless)
                        .help(L10n.t("accounts.scopes", language: lang))
                    }

                    if hasBadCreds {
                        Button {
                            model.route = .login(account.forge)
                        } label: {
                            Image(systemName: "key.fill")
                                .foregroundStyle(.red)
                        }
                        .buttonStyle(.borderless)
                    }

                    Button {
                        Task { await model.refreshAccountMetadata(account.id) }
                    } label: {
                        Image(systemName: "arrow.clockwise")
                    }
                    .buttonStyle(.borderless)
                    .help(L10n.t("accounts.refresh", language: lang))

                    Button(role: .destructive) {
                        Task { await model.removeAccount(account.id) }
                    } label: {
                        Image(systemName: "rectangle.portrait.and.arrow.right")
                            .foregroundStyle(.red)
                    }
                    .buttonStyle(.borderless)
                    .help(L10n.t("accounts.sign_out", language: lang))
                }
            }

            if bucket?.ssoRequired == true {
                HStack(spacing: 6) {
                    Image(systemName: "lock.shield").foregroundStyle(.orange)
                    Text(L10n.t("inbox.sso_banner", language: lang)).font(.caption2)
                    Spacer()
                    Button("PAT Settings") {
                        model.openAccountShortcut("pat", accountId: account.id)
                    }
                    .buttonStyle(.link)
                    .font(.caption2)
                }
                .padding(6)
                .background(Color.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
            }
        }
        .padding(10)
        .background(
            Color(nsColor: .controlBackgroundColor).opacity(0.75),
            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(Color(nsColor: .separatorColor).opacity(0.6), lineWidth: 0.75)
        )
    }
}

/// Inspects OAuth / PAT scopes for an enrolled account.
public struct AccountScopesView: View {
    let model: AppModel
    let accountId: String

    public init(model: AppModel, accountId: String) {
        self.model = model
        self.accountId = accountId
    }

    public var body: some View {
        let account = model.snapshot.accounts.first(where: { $0.id == accountId })
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Button {
                    model.route = .accounts
                } label: {
                    Label("Back", systemImage: "chevron.left")
                }
                .buttonStyle(.borderless)
                Spacer()
                Text(L10n.t("accounts.scopes", language: model.effectiveLanguage))
                    .font(.headline)
                Spacer()
            }
            .padding(.horizontal, 12)
            .padding(.top, 10)

            Divider()

            if let account {
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("@\(account.login) (\(account.hostname))")
                            .font(.subheadline.weight(.semibold))
                        Label(
                            account.scopeStatus.hasRequired ? "Required scopes satisfied" : "Missing required scopes: \(account.scopeStatus.missingRequired.joined(separator: ", "))",
                            systemImage: account.scopeStatus.hasRequired ? "checkmark.circle.fill" : "xmark.circle.fill"
                        )
                        .foregroundStyle(account.scopeStatus.hasRequired ? .green : .red)
                        .font(.caption)

                        if account.scopeStatus.externallyManagedCli {
                            Text("Managed by GitHub CLI (`gh auth refresh -s notifications`).")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }

                        Text("Granted Scopes:")
                            .font(.caption.weight(.semibold))
                            .foregroundStyle(.secondary)
                        if account.scopeStatus.granted.isEmpty {
                            Text("(None reported by server)")
                                .font(.caption)
                                .foregroundStyle(.tertiary)
                        } else {
                            Text(account.scopeStatus.granted.joined(separator: ", "))
                                .font(.caption.monospaced())
                        }

                        Button("Open Developer / Token Settings") {
                            model.openAccountShortcut("settings", accountId: account.id)
                        }
                        .controlSize(.small)
                    }
                    .padding(14)
                }
            }
        }
    }
}

/// Multi-forge enrollment view covering GitHub (PAT / OAuth Device Flow / GH CLI),
/// GitLab, Gitea/Forgejo/Codeberg, and Bitbucket Cloud.
public struct LoginView: View {
    @Bindable var model: AppModel
    @State private var selectedForge: String
    @State private var githubMethod: String = "pat" // "pat" | "device" | "cli"
    @State private var hostname: String = "github.com"
    @State private var token: String = ""
    @State private var email: String = ""
    @State private var clientId: String = ""
    @State private var fullScopes: Bool = true
    @State private var discoveredCliAccounts: [FfiGhCliAccount] = []
    @State private var isSubmitting: Bool = false
    @State private var errorMessage: String?

    public init(model: AppModel, initialForge: String) {
        self.model = model
        self._selectedForge = State(initialValue: initialForge)
        self._hostname = State(initialValue: Self.defaultHost(for: initialForge))
    }

    private static func defaultHost(for forge: String) -> String {
        switch forge {
        case "github": return "github.com"
        case "gitlab": return "gitlab.com"
        case "bitbucket": return "bitbucket.org"
        default: return ""
        }
    }

    public var body: some View {
        let lang = model.effectiveLanguage

        VStack(spacing: 0) {
            HStack {
                Text(L10n.t("accounts.add", language: lang))
                    .font(.headline)
                Spacer()
                if !model.snapshot.accounts.isEmpty {
                    Button("Cancel") {
                        model.cancelDeviceFlow()
                        model.route = .accounts
                    }
                    .buttonStyle(.borderless)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)

            Divider()

            Picker("Forge", selection: $selectedForge) {
                Text("GitHub").tag("github")
                Text("Gitea / Forgejo").tag("gitea")
                Text("Bitbucket").tag("bitbucket")
                Text("GitLab").tag("gitlab")
            }
            .pickerStyle(.segmented)
            .padding(12)
            .onChange(of: selectedForge) { _, newValue in
                hostname = Self.defaultHost(for: newValue)
                errorMessage = nil
                model.cancelDeviceFlow()
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    if selectedForge == "github" {
                        Picker("Method", selection: $githubMethod) {
                            Text("PAT").tag("pat")
                            Text("OAuth Device Flow").tag("device")
                            Text("GitHub CLI").tag("cli")
                        }
                        .pickerStyle(.segmented)
                    }

                    if selectedForge != "bitbucket" {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(L10n.t("login.hostname", language: lang))
                                .font(.caption.weight(.semibold))
                            TextField(selectedForge == "gitea" ? "https://codeberg.org" : "github.com", text: $hostname)
                                .textFieldStyle(.roundedBorder)
                        }
                    }

                    if selectedForge == "github" && githubMethod == "device" {
                        deviceFlowSection(lang: lang)
                    } else if selectedForge == "github" && githubMethod == "cli" {
                        githubCliSection(lang: lang)
                    } else {
                        patFormSection(lang: lang)
                    }

                    if let err = errorMessage {
                        Text(err)
                            .font(.caption)
                            .foregroundStyle(.red)
                    }
                }
                .padding(.horizontal, 14)
                .padding(.bottom, 14)
            }
        }
    }

    @ViewBuilder
    private func patFormSection(lang: AppLanguage) -> some View {
        if selectedForge == "bitbucket" {
            VStack(alignment: .leading, spacing: 4) {
                Text(L10n.t("login.email", language: lang))
                    .font(.caption.weight(.semibold))
                TextField("you@company.com", text: $email)
                    .textFieldStyle(.roundedBorder)
            }
        }

        VStack(alignment: .leading, spacing: 4) {
            Text(L10n.t("login.token", language: lang))
                .font(.caption.weight(.semibold))
            SecureField("••••••••••••", text: $token)
                .textFieldStyle(.roundedBorder)
        }

        Button {
            Task { await submitPAT() }
        } label: {
            if isSubmitting {
                ProgressView().controlSize(.small)
            } else {
                Text(L10n.t("login.sign_in", language: lang))
            }
        }
        .buttonStyle(.borderedProminent)
        .disabled(isSubmitting || token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
    }

    @ViewBuilder
    private func deviceFlowSection(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(L10n.t("login.client_id", language: lang))
                .font(.caption.weight(.semibold))
            TextField("Ov23li...", text: $clientId)
                .textFieldStyle(.roundedBorder)

            Toggle("Include private repository enrichment (`repo` scope)", isOn: $fullScopes)
                .font(.caption)

            if let session = model.activeDeviceFlow {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Enter code on GitHub (copied to clipboard):")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    Text(session.userCode)
                        .font(.title2.monospaced().bold())
                    HStack {
                        ProgressView().controlSize(.small)
                        Text("Waiting for authorization…")
                            .font(.caption)
                        Spacer()
                        Button("Cancel") { model.cancelDeviceFlow() }
                            .controlSize(.small)
                    }
                }
                .padding(10)
                .forgeCueSurface(useGlass: model.useGlassDesign, cornerRadius: 8)
            } else {
                Button(L10n.t("login.start_device_flow", language: lang)) {
                    Task {
                        errorMessage = nil
                        do {
                            try await model.startGitHubDeviceFlow(
                                hostname: hostname,
                                clientId: clientId,
                                fullScopes: fullScopes
                            )
                        } catch {
                            errorMessage = error.localizedDescription
                        }
                    }
                }
                .buttonStyle(.borderedProminent)
                .disabled(clientId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
    }

    @ViewBuilder
    private func githubCliSection(lang: AppLanguage) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Button("Discover `gh` Accounts") {
                    Task {
                        errorMessage = nil
                        do {
                            discoveredCliAccounts = try await model.discoverGitHubCliAccounts(hostname: hostname)
                        } catch {
                            errorMessage = error.localizedDescription
                        }
                    }
                }
                .controlSize(.small)

                Button(L10n.t("login.use_gh_cli", language: lang)) {
                    Task { await submitGitHubCli(kind: nil, login: nil) }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
            }

            ForEach(Array(discoveredCliAccounts.enumerated()), id: \.offset) { _, acct in
                HStack {
                    Text(acct.login.map { "@\($0)" } ?? "Environment token (\(acct.tokenSource ?? "GH_TOKEN"))")
                        .font(.caption)
                    Spacer()
                    Button("Enroll") {
                        Task { await submitGitHubCli(kind: acct.kind, login: acct.login) }
                    }
                    .controlSize(.mini)
                }
                .padding(6)
                .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 6))
            }
        }
    }

    private func submitPAT() async {
        isSubmitting = true
        errorMessage = nil
        defer { isSubmitting = false }
        do {
            try await model.addAccountPAT(
                forge: selectedForge,
                hostname: hostname,
                token: token,
                username: selectedForge == "bitbucket" ? email : nil
            )
            token = ""
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func submitGitHubCli(kind: String?, login: String?) async {
        isSubmitting = true
        errorMessage = nil
        defer { isSubmitting = false }
        do {
            try await model.addGitHubCliAccount(hostname: hostname, kind: kind, login: login)
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}
