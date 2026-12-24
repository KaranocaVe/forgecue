import ForgeCueFFI
import SwiftUI

/// Serene macOS 27 modal sheet for enrolling a GitHub, GitLab, Gitea/Forgejo, or Bitbucket account.
///
/// Modeled directly on Apple Mail Add Account (`02_mail_welcome`) and Apple Sign In (`18_get-started`):
/// - Centered Forge emblem + bold headline + calm subtitle with generous breathing room.
/// - Clean grouped credentials form (`sheets.md`, `buttons.md`), inline validation errors,
///   explicit `Cancel` (`Esc`) and a single `.borderedProminent` primary CTA (`Return`).
public struct AddAccountSheet: View {
    @Bindable var store: AppStore
    @Environment(\.dismiss) private var dismiss

    @State private var selectedForge: String
    @State private var githubMethod: String = "pat" // "pat" | "device" | "cli"
    @State private var hostname: String
    @State private var token: String = ""
    @State private var email: String = ""
    @State private var clientId: String = ""
    @State private var fullScopes: Bool = true
    @State private var discoveredCliAccounts: [FfiGhCliAccount] = []
    @State private var isSubmitting: Bool = false
    @State private var errorMessage: String?

    public init(store: AppStore, initialForge: String = "github") {
        self.store = store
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
        let lang = store.effectiveLanguage

        VStack(spacing: 0) {
            // Serene Apple Sign-In header (`18_get-started`, `02_mail_welcome`)
            VStack(spacing: 10) {
                CategoryIconBadge(
                    symbolName: PresentationMapping.forgeSymbol(selectedForge),
                    tint: PresentationMapping.forgeTint(selectedForge),
                    size: 50,
                    iconScale: 0.48
                )

                Text(L10n.t("accounts.add_title", language: lang))
                    .font(.title2.weight(.bold))

                Text(L10n.t("accounts.add_subtitle", language: lang))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)

                Picker(L10n.t("accounts.field.forge", language: lang), selection: $selectedForge) {
                    Text("GitHub").tag("github")
                    Text("GitLab").tag("gitlab")
                    Text("Gitea / Forgejo").tag("gitea")
                    Text("Bitbucket").tag("bitbucket")
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .padding(.top, 4)
                .onChange(of: selectedForge) { _, newValue in
                    hostname = Self.defaultHost(for: newValue)
                    errorMessage = nil
                    discoveredCliAccounts = []
                    store.cancelDeviceFlow()
                }
            }
            .padding(.horizontal, 24)
            .padding(.top, 22)
            .padding(.bottom, 14)

            Divider()

            Form {
                if selectedForge == "github" {
                    Section {
                        Picker(L10n.t("login.section.method", language: lang), selection: $githubMethod) {
                            Text(L10n.t("login.method.pat", language: lang)).tag("pat")
                            Text(L10n.t("login.method.device", language: lang)).tag("device")
                            Text(L10n.t("login.method.cli", language: lang)).tag("cli")
                        }
                    }
                }

                if selectedForge != "bitbucket" {
                    Section(L10n.t("login.section.server", language: lang)) {
                        TextField(
                            L10n.t("login.hostname", language: lang),
                            text: $hostname,
                            prompt: Text(selectedForge == "gitea" ? "https://codeberg.org" : Self.defaultHost(for: selectedForge))
                        )
                    }
                }

                if selectedForge == "github" && githubMethod == "device" {
                    deviceFlowSection(lang: lang)
                } else if selectedForge == "github" && githubMethod == "cli" {
                    githubCliSection(lang: lang)
                } else {
                    patSection(lang: lang)
                }

                if let err = errorMessage {
                    Section {
                        Label(err, systemImage: "exclamationmark.circle.fill")
                            .foregroundStyle(.red)
                    }
                }
            }
            .formStyle(.grouped)

            Divider()

            // Standard macOS sheet footer: Cancel (Esc) + single prominent CTA (Return)
            HStack {
                Button(L10n.t("action.cancel", language: lang), role: .cancel) {
                    store.cancelDeviceFlow()
                    store.presentingAddAccountForge = nil
                    dismiss()
                }
                .keyboardShortcut(.cancelAction)

                Spacer()

                if isSubmitting {
                    ProgressView()
                        .controlSize(.small)
                        .padding(.trailing, 4)
                }

                primarySheetButton(lang: lang)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 14)
        }
        .frame(width: 480, height: 500)
    }

    @ViewBuilder
    private func patSection(lang: AppLanguage) -> some View {
        Section(L10n.t("login.section.credentials", language: lang)) {
            if selectedForge == "bitbucket" {
                TextField(
                    L10n.t("login.email", language: lang),
                    text: $email,
                    prompt: Text("name@example.com")
                )
            }

            SecureField(
                L10n.t("login.token", language: lang),
                text: $token,
                prompt: Text(L10n.t("login.token_placeholder", language: lang))
            )
        }
    }

    @ViewBuilder
    private func deviceFlowSection(lang: AppLanguage) -> some View {
        Section(L10n.t("login.section.oauth", language: lang)) {
            TextField(
                L10n.t("login.client_id", language: lang),
                text: $clientId,
                prompt: Text("Ov23li...")
            )
            Toggle(L10n.t("login.full_scopes", language: lang), isOn: $fullScopes)

            if let session = store.activeDeviceFlow {
                VStack(alignment: .leading, spacing: 8) {
                    Text(L10n.t("login.device_code_hint", language: lang))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                    HStack {
                        Text(session.userCode)
                            .font(.title2.monospaced().bold())
                            .textSelection(.enabled)
                        Spacer()
                        ProgressView()
                            .controlSize(.small)
                        Text(L10n.t("login.waiting_authorization", language: lang))
                            .font(.callout)
                            .foregroundStyle(.secondary)
                    }
                }
                .padding(.vertical, 4)
            }
        }
    }

    @ViewBuilder
    private func githubCliSection(lang: AppLanguage) -> some View {
        Section(L10n.t("login.section.gh_cli", language: lang)) {
            LabeledContent(L10n.t("login.gh_cli_discover_hint", language: lang)) {
                Button(L10n.t("login.discover_cli", language: lang)) {
                    Task {
                        errorMessage = nil
                        do {
                            discoveredCliAccounts = try await store.discoverGitHubCliAccounts(hostname: hostname)
                        } catch {
                            errorMessage = error.localizedDescription
                        }
                    }
                }
            }

            ForEach(Array(discoveredCliAccounts.enumerated()), id: \.offset) { _, acct in
                LabeledContent(
                    acct.login.map { "@\($0)" }
                        ?? L10n.f("login.env_token", language: lang, acct.tokenSource ?? "GH_TOKEN")
                ) {
                    Button(L10n.t("login.sign_in", language: lang)) {
                        Task { await submitGitHubCli(kind: acct.kind, login: acct.login) }
                    }
                    .disabled(isSubmitting)
                }
            }
        }
    }

    @ViewBuilder
    private func primarySheetButton(lang: AppLanguage) -> some View {
        if selectedForge == "github" && githubMethod == "device" {
            if store.activeDeviceFlow == nil {
                Button(L10n.t("login.start_device_flow", language: lang)) {
                    Task {
                        errorMessage = nil
                        do {
                            try await store.startGitHubDeviceFlow(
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
                .keyboardShortcut(.defaultAction)
                .disabled(clientId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        } else if selectedForge == "github" && githubMethod == "cli" {
            Button(L10n.t("login.use_gh_cli", language: lang)) {
                Task { await submitGitHubCli(kind: nil, login: nil) }
            }
            .buttonStyle(.borderedProminent)
            .keyboardShortcut(.defaultAction)
            .disabled(isSubmitting)
        } else {
            Button(L10n.t("login.sign_in", language: lang)) {
                Task { await submitPAT() }
            }
            .buttonStyle(.borderedProminent)
            .keyboardShortcut(.defaultAction)
            .disabled(isSubmitting || token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
    }

    private func submitPAT() async {
        isSubmitting = true
        errorMessage = nil
        defer { isSubmitting = false }
        do {
            try await store.addAccountPAT(
                forge: selectedForge,
                hostname: hostname,
                token: token,
                username: selectedForge == "bitbucket" ? email : nil
            )
            token = ""
            dismiss()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func submitGitHubCli(kind: String?, login: String?) async {
        isSubmitting = true
        errorMessage = nil
        defer { isSubmitting = false }
        do {
            try await store.addGitHubCliAccount(hostname: hostname, kind: kind, login: login)
            dismiss()
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}
